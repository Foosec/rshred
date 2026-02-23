use crate::utils::format_size;
use leptos::prelude::*;
use shared_types::{Disk, ErasureTask};

#[component]
pub fn DiskList(
    disks: ReadSignal<Vec<Disk>>,
    selected_disks: ReadSignal<Vec<Disk>>,
    set_selected_disks: WriteSignal<Vec<Disk>>,
    erasure_tasks: ReadSignal<Vec<ErasureTask>>,
    refresh_disks: Callback<()>,
) -> impl IntoView {
    // Toggle disk selection
    let toggle_disk_selection = move |disk: Disk| {
        set_selected_disks.update(|current| {
            if let Some(pos) = current
                .iter()
                .position(|d| d.dev_path == disk.dev_path)
            {
                current.remove(pos);
            } else {
                current.push(disk);
            }
        });
    };

    let is_disk_in_use = move |disk: &Disk| {
        erasure_tasks
            .get()
            .iter()
            .any(|task| {
                task.disk.dev_path == disk.dev_path
                    && task.status == shared_types::ErasureStatus::InProgress
            })
    };

    view! {
        <div class="section">
            <h2>"Available Disks"</h2>
            <div class="disk-list-controls">
                <button on:click=move |_| {
                    refresh_disks.run(());
                }>"Refresh"</button>
            </div>
            <table class="disk-table">
                <thead>
                    <tr>
                        <th>"Select"</th>
                        <th>"Name"</th>
                        <th>"Type"</th>
                        <th>"Size"</th>
                        <th>"Path"</th>
                        <th>"Serial"</th>
                        <th>"Mounted"</th>
                        <th>"Removable"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || disks.get()
                        key=|disk| disk.dev_path.clone()
                        children=move |disk: Disk| {
                            let disk_for_toggle = disk.clone();
                            let disk_path_for_selected = disk.dev_path.clone();
                            let disk_path_for_checked = disk.dev_path.clone();
                            let disk_for_checked = disk.clone();
                            let disk_for_disabled = disk.clone();

                            view! {
                                <tr class:selected=move || {
                                    selected_disks.with(|sel| {
                                        sel.iter().any(|d| d.dev_path == disk_path_for_selected)
                                    })
                                }>
                                    <td>
                                        <input
                                            type="checkbox"
                                            prop:checked=move || {
                                                !is_disk_in_use(&disk_for_checked)
                                                    && selected_disks.with(|sel| {
                                                        sel.iter().any(|d| d.dev_path == disk_path_for_checked)
                                                    })
                                            }
                                            on:change=move |_| toggle_disk_selection(disk_for_toggle.clone())
                                            prop:disabled=move || is_disk_in_use(&disk_for_disabled)
                                        />
                                    </td>
                                    <td>{disk.name.clone()}</td>
                                    <td>{format!("{:?}", disk.disk_type)}</td>
                                    <td>{format_size(disk.size)}</td>
                                    <td>{disk.dev_path.to_string_lossy().to_string()}</td>
                                    <td>{disk.serial.clone().unwrap_or_else(|| "-".to_string())}</td>
                                    <td>
                                        {if disk.mounted {
                                            disk.mount_path.as_ref().map(|paths| paths.join(", ")).unwrap_or_default()
                                        } else {
                                            "Not mounted".to_string()
                                        }}
                                    </td>
                                    <td>{if disk.is_removable { "Yes" } else { "No" }}</td>
                                </tr>
                            }
                        }
                    />
                </tbody>
            </table>
        </div>
    }
}
