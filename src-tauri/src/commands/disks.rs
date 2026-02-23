use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use log;
use shared_types::{
    Disk, DiskType, ErasureProfile, ErasureStatus, ProgressEvent,
};
use tauri::ipc::Channel;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

fn try_enable_o_sync(file: &std::fs::File) {
    let fd = file.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 {
            log::warn!("fcntl(F_GETFL) failed while enabling O_SYNC");
            return;
        }
        if libc::fcntl(fd, libc::F_SETFL, flags | libc::O_SYNC) < 0 {
            // Some file types / kernels may refuse changing flags after open.
            log::warn!("fcntl(F_SETFL, O_SYNC) failed; continuing without O_SYNC on udisks FD");
        }
    }
}

async fn open_block_device_for_write(disk: &Disk) -> Result<std::fs::File, tauri::Error> {
    if unsafe { libc::geteuid() } == 0 {
        return fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_SYNC)
            .open(&disk.dev_path)
            .map_err(|e| {
                tauri::Error::from(anyhow::Error::msg(format!(
                    "Failed to open disk {}: {e}",
                    disk.dev_path.display()
                )))
            });
    }

    let dev_name = disk
        .dev_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| {
            tauri::Error::from(anyhow::Error::msg("Invalid device path"))
        })?;

    let object_path = format!(
        "/org/freedesktop/UDisks2/block_devices/{dev_name}"
    );

    let conn = zbus::Connection::system().await.map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(format!(
            "Failed to connect to system bus (udisks2 required): {e}"
        )))
    })?;

    let proxy = zbus::Proxy::new(
        &conn,
        "org.freedesktop.UDisks2",
        object_path,
        "org.freedesktop.UDisks2.Block",
    )
    .await
    .map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(format!(
            "Failed to create udisks2 proxy: {e}"
        )))
    })?;

    let options: std::collections::HashMap<&str, zbus::zvariant::OwnedValue> =
        std::collections::HashMap::new();

    let fd: zbus::zvariant::OwnedFd = proxy
        .call("OpenDevice", &("rw", options))
        .await
        .map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(format!(
                "udisks2 OpenDevice denied/failed (Polkit?): {e}"
            )))
        })?;

    // udisks2 returns a valid file descriptor for the block device.
    // Convert into std types so ownership is handled correctly (single close).
    let owned_fd: std::os::fd::OwnedFd = fd.into();
    let file = std::fs::File::from(owned_fd);
    try_enable_o_sync(&file);
    Ok(file)
}

fn stop_requests() -> &'static Mutex<HashSet<String>> {
    static STOP_REQUESTS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    STOP_REQUESTS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn request_stop(disk_path: String) {
    if let Ok(mut requests) = stop_requests().lock() {
        requests.insert(disk_path);
    }
}

fn take_stop_request(disk_path: &str) -> bool {
    if let Ok(mut requests) = stop_requests().lock() {
        return requests.remove(disk_path);
    }
    false
}

fn clear_stop_request(disk_path: &str) {
    if let Ok(mut requests) = stop_requests().lock() {
        requests.remove(disk_path);
    }
}

fn read_trimmed(path: impl AsRef<std::path::Path>) -> io::Result<String> {
    fs::read_to_string(path.as_ref()).map(|s| s.trim().to_string())
}

fn read_sysfs_num<T: std::str::FromStr>(path: impl AsRef<std::path::Path>) -> io::Result<T> {
    let path_ref = path.as_ref();
    let content = match read_trimmed(path_ref) {
        Ok(c) => c,
        Err(e) => {
            return Err(e);
        }
    };
    match content.parse::<T>() {
        Ok(val) => Ok(val),
        Err(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "Parse error")),
    }
}

fn disk_info(disk_name: String) -> Option<Disk> {
    let disk_path = PathBuf::from(format!("/sys/block/{}", disk_name));

    let size = match read_sysfs_num::<u64>(disk_path.join("size")) {
        Ok(sectors) => sectors * 512, // fuck me if theres docs on this: https://www.kernel.org/doc/Documentation/ABI/stable/sysfs-block
        Err(_) => {
            log::warn!("Failed to read size for disk {}, skipping", disk_name);
            return None;
        }
    };

    let is_removable = match read_sysfs_num::<u8>(disk_path.join("removable")) {
        Ok(val) => val == 1,
        Err(_) => {
            log::warn!(
                "Failed to read removable status for disk {}, defaulting to false",
                disk_name
            );
            return None;
        }
    };

    let serial = match read_trimmed(disk_path.join("device/serial")) {
        Ok(s) => Some(s),
        Err(_) => None,
    };

    let vendor_model = match read_trimmed(disk_path.join("device/model")) {
        Ok(s) => s,
        Err(_) => disk_name.clone(),
    };
    let vendor = match read_trimmed(disk_path.join("device/vendor")) {
        Ok(v) => v,
        Err(_) => "Unknown".to_string(),
    };
    let model = format!("{} {}", vendor.trim(), vendor_model.trim());

    let disk_type = if is_removable {
        DiskType::USB
    } else if disk_name.starts_with("nvme") {
        DiskType::NVMe
    } else if let Ok(rot) = read_trimmed(disk_path.join("queue/rotational")) {
        if rot == "0" {
            DiskType::SSD
        } else {
            DiskType::HDD
        }
    } else {
        DiskType::Unknown
    };

    let phy_block_size = match read_sysfs_num::<u32>(disk_path.join("queue/physical_block_size")) {
        Ok(size) => size,
        Err(_) => {
            log::warn!(
                "Failed to read physical block size for disk {}, defaulting to 512",
                disk_name
            );
            512
        }
    };

    let logical_block_size = match read_sysfs_num::<u32>(disk_path.join("queue/logical_block_size"))
    {
        Ok(size) => size,
        Err(_) => {
            log::warn!(
                "Failed to read logical block size for disk {}, defaulting to 512",
                disk_name
            );
            512
        }
    };

    let optimal_io_size = match read_sysfs_num::<u32>(disk_path.join("queue/optimal_io_size")) {
        Ok(size) => size,
        Err(_) => {
            log::warn!(
                "Failed to read optimal I/O size for disk {}, defaulting to 0",
                disk_name
            );
            0
        }
    };

    let dev_path = PathBuf::from(format!("/dev/{}", disk_name));

    let mount_points = get_mount_points(&dev_path);

    let _disk = Disk {
        serial,
        name: model.trim().to_string(),
        size,
        dev_path: PathBuf::from(format!("/dev/{disk_name}")),
        mount_path: if mount_points.is_empty() {
            None
        } else {
            Some(mount_points.clone())
        },
        is_removable,
        disk_type,
        mounted: !mount_points.is_empty(),
        phy_block_size,
        logical_block_size,
        optimal_io_size,
    };

    Some(_disk)
}

#[tauri::command]
pub fn disks() -> Vec<Disk> {
    let mut disks = Vec::new();

    let block_dir = match fs::read_dir("/sys/block") {
        Ok(d) => d,
        Err(e) => {
            log::error!("Failed to read /sys/block: {e}");
            return disks;
        }
    };

    for entry in block_dir.flatten() {
        let disk_name = entry.file_name().to_string_lossy().to_string();

        if disk_name.starts_with("loop")
            || disk_name.starts_with("ram")
            || disk_name.starts_with("dm-")
        {
            continue;
        }

        disks.push(match disk_info(disk_name) {
            Some(disk) => disk,
            None => continue,
        });
    }

    disks
}

#[tauri::command]
pub async fn cmd_erase_disk(
    disk: Disk,
    profile: ErasureProfile,
    on_event: Channel<ProgressEvent>,
) -> Result<(), tauri::Error> {
    let (event_sender, mut event_receiver): (
        UnboundedSender<ProgressEvent>,
        tokio::sync::mpsc::UnboundedReceiver<ProgressEvent>,
    ) = unbounded_channel();
    let on_event = on_event;
    tauri::async_runtime::spawn(async move {
        while let Some(event) = event_receiver.recv().await {
            let _ = on_event.send(event);
        }
    });
    // Pass a Channel that uses the lambda to handle events
    erase_disk(disk, profile, event_sender).await
}

#[tauri::command]
pub fn cmd_stop_erase_disk(disk_path: String) {
    request_stop(disk_path);
}

pub async fn erase_disk(
    disk: Disk,
    profile: ErasureProfile,
    on_event: UnboundedSender<ProgressEvent>,
) -> Result<(), tauri::Error> {
    if disk.mounted {
        return Err(tauri::Error::from(anyhow::Error::msg(
            "Refusing to erase a mounted disk. Unmount it first.",
        )));
    }

    let disk_clone = disk.clone();
    let profile_clone = profile.clone();
    let (result_sender, result_receiver) = std::sync::mpsc::channel();
    let disk_path_key = disk_clone.dev_path.to_string_lossy().to_string();
    clear_stop_request(&disk_path_key);

    let mut device_file = open_block_device_for_write(&disk_clone).await?;

    std::thread::spawn(move || {
        let total_steps = profile_clone.steps.len();
        for (step_index, p) in profile_clone.steps.iter().cloned().enumerate() {
            for pass in 0..p.passes {
                let algorithm = p.algorithm.clone();
                let mut fill_reader = algorithm.to_fill_reader();
                log::info!(
                    "Erasing disk {}: Step with algorithm {:?}, pass {}/{}",
                    disk_clone.dev_path.display(),
                    algorithm,
                    pass + 1,
                    p.passes
                );
                if let Err(e) = device_file.seek(SeekFrom::Start(0)) {
                    let _ = result_sender.send(Err(tauri::Error::from(anyhow::Error::msg(
                        format!("Failed to seek disk to start: {e}"),
                    ))));
                    return;
                }
                let block_size = disk_clone.logical_block_size as usize * 1024 * 8;
                let mut pass_written = 0u64;
                let mut buffer = vec![0u8; block_size];
                let pass_start = Instant::now();
                let mut last_event_sent = Instant::now();
                loop {
                    if take_stop_request(&disk_path_key) {
                        let progress = if disk_clone.size > 0 {
                            ((pass_written as f64 / disk_clone.size as f64) * 100.0) as u8
                        } else {
                            0
                        };
                        let _ = on_event.send(ProgressEvent {
                            message: "Stopped by user".to_string(),
                            status: ErasureStatus::Stopped,
                            step: step_index as u32,
                            total_steps: total_steps as u32,
                            progress,
                            current_speed_bps: None,
                        });
                        let _ = result_sender.send(Ok(()));
                        return;
                    }

                    match fill_reader.read(&mut buffer).map_err(|e| {
                        tauri::Error::from(anyhow::Error::msg(format!(
                            "Failed to read data for erasure: {}",
                            e
                        )))
                    }) {
                        Ok(0) => break, // EOF
                        Ok(n) => {
                            match device_file.write_all(&buffer[..n]) {
                                Ok(_) => {}
                                Err(e) => {
                                    // Ignore expected errors: EOF or no space left on device
                                    if let Some(os_err) = e.raw_os_error() {
                                        // 28 = ENOSPC, 5 = EIO (sometimes for end of device), 0 = unexpected
                                        if os_err == libc::ENOSPC {
                                            log::info!(
                                                "Reached end of device (ENOSPC) on disk {}: {}",
                                                disk_clone.dev_path.display(),
                                                e
                                            );
                                            break;
                                        }
                                    }
                                    if e.kind() == std::io::ErrorKind::WriteZero
                                        || e.kind() == std::io::ErrorKind::UnexpectedEof
                                    {
                                        log::info!("Reached end of device (write zero/unexpected eof) on disk {}: {}", disk_clone.dev_path.display(), e);
                                        break;
                                    }
                                    log::error!(
                                        "Failed to write to disk {}: {}",
                                        disk_clone.dev_path.display(),
                                        e
                                    );
                                    let _ = result_sender.send(Err(tauri::Error::from(
                                        anyhow::Error::msg(format!(
                                            "Failed to write to disk: {}",
                                            e
                                        )),
                                    )));
                                    return;
                                }
                            }

                            pass_written += n as u64;
                            if last_event_sent.elapsed().as_millis() >= 250 {
                                let progress =
                                    (pass_written as f64 / disk_clone.size as f64) * 100.0;
                                let elapsed_secs = pass_start.elapsed().as_secs_f64();
                                let current_speed_bps = if elapsed_secs > 0.0 {
                                    Some((pass_written as f64 / elapsed_secs) as u64)
                                } else {
                                    None
                                };
                                let _ = on_event.send(ProgressEvent {
                                    message: format!("Pass {}/{} of current step", pass, p.passes),
                                    status: ErasureStatus::InProgress,
                                    step: step_index as u32,
                                    total_steps: total_steps as u32,
                                    progress: progress as u8,
                                    current_speed_bps,
                                });
                                last_event_sent = Instant::now();
                            }
                        }
                        Err(e) => {
                            log::error!(
                                "Error during erasure on disk {}: {}",
                                disk_clone.dev_path.display(),
                                e
                            );
                            let _ = result_sender.send(Err(e));
                            return;
                        }
                    }
                }
                let _ = on_event.send(ProgressEvent {
                    message: format!("Pass {}/{} of current step", pass, p.passes),
                    status: ErasureStatus::Completed,
                    step: step_index as u32,
                    total_steps: total_steps as u32,
                    progress: 100,
                    current_speed_bps: None,
                });
            }
        }
        let _ = result_sender.send(Ok(()));
    });
    // Await the result from the thread
    match tokio::task::spawn_blocking(move || result_receiver.recv().unwrap_or(Ok(()))).await {
        Ok(res) => res,
        Err(e) => Err(tauri::Error::from(anyhow::Error::msg(format!(
            "Thread join error: {}",
            e
        )))),
    }
}

// Helper function to get mount points using /proc/mounts
fn get_mount_points(dev_path: &PathBuf) -> Vec<String> {
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();

    mounts
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() > 1 && parts[0].starts_with(dev_path.to_string_lossy().as_ref()) {
                Some(parts[1].to_string())
            } else {
                None
            }
        })
        .collect()
}
