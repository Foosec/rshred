use leptos::prelude::*;
use leptos::{logging::log, task::spawn_local};
use crate::utils::format_size;
use serde_json::json;
use shared_types::{Disk, ErasureProfile, ErasureTask, ProgressEvent};
use uuid::Uuid;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    fn invoke(cmd: &str, args: JsValue) -> js_sys::Promise;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = Channel)]
    type Channel;

    #[wasm_bindgen(constructor, js_namespace = ["window", "__TAURI__", "core"], js_class = "Channel")]
    fn new() -> Channel;
}

fn persist_erasure_task(task: ErasureTask) {
    spawn_local(async move {
        let persist_args = json!({ "task": task });
        let persist_promise = invoke(
            "upsert_erasure_task",
            serde_wasm_bindgen::to_value(&persist_args).unwrap(),
        );
        if let Err(err) = JsFuture::from(persist_promise).await {
            log!("Failed to persist task: {:?}", err);
        }
    });
}

#[component]
pub fn ErasurePanel(
    _disks: ReadSignal<Vec<Disk>>,

    selected_disks: ReadSignal<Vec<Disk>>,
    set_selected_disks: WriteSignal<Vec<Disk>>,
    
    selected_profile: ReadSignal<Option<ErasureProfile>>,

    erasure_tasks: ReadSignal<Vec<ErasureTask>>,
    set_erasure_tasks: WriteSignal<Vec<ErasureTask>>,
    refresh_past_tasks: Callback<()>,
) -> impl IntoView {

    // Function to start erasure process
    let start_erasure = move |_| {
        let selected = selected_disks.get();
        let Some(profile) = selected_profile.get() else {
            log!("No erasure profile selected");
            return;
        };
        if selected.is_empty() {
            log!("No disks selected for erasure");
            return;
        }

        let disks_to_start: Vec<Disk> = selected
            .into_iter()
            .filter(|disk| {
                !erasure_tasks.get_untracked().iter().any(|task| {
                    task.disk.dev_path == disk.dev_path
                        && task.status == shared_types::ErasureStatus::InProgress
                })
            })
            .collect();

        if disks_to_start.is_empty() {
            log!("All selected disks are already being erased");
            return;
        }

        let initial_tasks: Vec<ErasureTask> = disks_to_start
            .iter()
            .map(|disk| ErasureTask {
                id: Uuid::new_v4().to_string(),
                disk: disk.clone(),
                profile: profile.clone(),
                status: shared_types::ErasureStatus::InProgress,
                start_time: chrono::Utc::now(),
                end_time: None,
                progress: 0,
                current_speed_bps: None,
            })
            .collect();
        let initial_tasks_for_start = initial_tasks.clone();

        set_selected_disks.update(|current| {
            current.retain(|disk| {
                !disks_to_start
                    .iter()
                    .any(|started| started.dev_path == disk.dev_path)
            });
        });

        set_erasure_tasks.update(|tasks| {
            tasks.extend(initial_tasks);
        });

        // Start erasure for each disk
        for task in initial_tasks_for_start {
            let disk_for_listener = task.disk.clone();
            let disk_for_invoke = task.disk.clone();
            let task_id = task.id.clone();
            let profile_clone = profile.clone();
            let set_erasure_tasks_for_listener = set_erasure_tasks;

            // Set up channel for this disk's progress
            let channel = Channel::new();
            let disk_path_for_listener = disk_for_listener.dev_path;
            let onmessage = Closure::wrap(Box::new(move |event: JsValue| {
                if let Ok(progress_data) = serde_wasm_bindgen::from_value::<ProgressEvent>(event) {
                    set_erasure_tasks_for_listener.update(|tasks| {
                        if let Some(task) = tasks
                            .iter_mut()
                            .find(|t| t.disk.dev_path == disk_path_for_listener)
                        {
                            task.progress = progress_data.progress as u8;
                            task.current_speed_bps = progress_data.current_speed_bps;
                            if progress_data.status == shared_types::ErasureStatus::Failed {
                                task.status = shared_types::ErasureStatus::Failed;
                                task.end_time = Some(chrono::Utc::now());
                                task.current_speed_bps = None;
                            } else if progress_data.status == shared_types::ErasureStatus::Stopped {
                                task.status = shared_types::ErasureStatus::Stopped;
                                task.end_time = Some(chrono::Utc::now());
                                task.current_speed_bps = None;
                            }
                        }
                    });
                }
            }) as Box<dyn FnMut(JsValue)>);
            let _ = js_sys::Reflect::set(
                channel.as_ref(),
                &JsValue::from_str("onmessage"),
                onmessage.as_ref().unchecked_ref(),
            );
            onmessage.forget();

            // Persist initial task record
            persist_erasure_task(task.clone());

            // Start erasure process
            let set_erasure_tasks_for_invoke = set_erasure_tasks;
            let disk_path_for_error = disk_for_invoke.dev_path.clone();
            let task_id_for_done = task_id.clone();
            let refresh_past_tasks_for_done = refresh_past_tasks;
            spawn_local(async move {
                let args = js_sys::Object::new();
                let _ = js_sys::Reflect::set(
                    &args,
                    &JsValue::from_str("disk"),
                    &serde_wasm_bindgen::to_value(&disk_for_invoke).unwrap(),
                );
                let _ = js_sys::Reflect::set(
                    &args,
                    &JsValue::from_str("profile"),
                    &serde_wasm_bindgen::to_value(&profile_clone).unwrap(),
                );
                let _ =
                    js_sys::Reflect::set(&args, &JsValue::from_str("onEvent"), channel.as_ref());

                let promise = invoke("cmd_erase_disk", args.into());
                match JsFuture::from(promise).await {
                    Ok(_) => {
                        let completed_task = {
                            let mut completed = None;
                            set_erasure_tasks_for_invoke.update(|tasks| {
                                if let Some(task) =
                                    tasks.iter_mut().find(|t| t.id == task_id_for_done)
                                {
                                    if task.status != shared_types::ErasureStatus::InProgress {
                                        return;
                                    }
                                    task.status = shared_types::ErasureStatus::Completed;
                                    task.progress = 100;
                                    task.end_time = Some(chrono::Utc::now());
                                    task.current_speed_bps = None;
                                    completed = Some(task.clone());
                                }
                            });
                            completed
                        };
                        if let Some(task) = completed_task {
                            persist_erasure_task(task);
                            refresh_past_tasks_for_done.run(());
                        }
                    }
                    Err(err) => {
                        log!("Erase disk command failed: {:?}", err);
                        let failed_task = {
                            let mut failed = None;
                            set_erasure_tasks_for_invoke.update(|tasks| {
                            if let Some(task) = tasks
                                .iter_mut()
                                .find(|t| t.disk.dev_path == disk_path_for_error)
                            {
                                if task.status != shared_types::ErasureStatus::InProgress {
                                    return;
                                }
                                task.status = shared_types::ErasureStatus::Failed;
                                task.end_time = Some(chrono::Utc::now());
                                task.current_speed_bps = None;
                                    failed = Some(task.clone());
                            }
                            });
                            failed
                        };
                        if let Some(task) = failed_task {
                            persist_erasure_task(task);
                            refresh_past_tasks_for_done.run(());
                        }
                    }
                }
            });
        }
    };

    // Stop one in-progress erasure by disk path
    let stop_erasure = move |disk_path: std::path::PathBuf| {
        let set_erasure_tasks_for_stop = set_erasure_tasks;
        let refresh_past_tasks_for_stop = refresh_past_tasks;
        spawn_local(async move {
            let args = json!({ "diskPath": disk_path.to_string_lossy().to_string() });
            let promise = invoke(
                "cmd_stop_erase_disk",
                serde_wasm_bindgen::to_value(&args).unwrap(),
            );
            if let Err(err) = JsFuture::from(promise).await {
                log!("Failed to request stop: {:?}", err);
                return;
            }

            let stopped_task = {
                let mut stopped = None;
                set_erasure_tasks_for_stop.update(|tasks| {
                    if let Some(task) = tasks
                        .iter_mut()
                        .find(|t| {
                            t.disk.dev_path == disk_path
                                && t.status == shared_types::ErasureStatus::InProgress
                        })
                    {
                        task.status = shared_types::ErasureStatus::Stopped;
                        task.end_time = Some(chrono::Utc::now());
                        task.current_speed_bps = None;
                        stopped = Some(task.clone());
                    }
                });
                stopped
            };

            if let Some(task) = stopped_task {
                persist_erasure_task(task);
                refresh_past_tasks_for_stop.run(());
            }
        });
    };

    // Check if we can start erasure
    let can_start_erasure = move || {
        let selected = selected_disks.get();
        !selected.is_empty()
            && selected_profile.get().is_some()
            && selected.into_iter().any(|disk| {
                !erasure_tasks.get().iter().any(|task| {
                    task.disk.dev_path == disk.dev_path
                        && task.status == shared_types::ErasureStatus::InProgress
                })
            })
    };


    view! {
        <div class="section">
            <h2>"Erase Disks"</h2>

            <div class="erasure-controls">
                <div class="erasure-info">
                    <p>
                        "Selected Disks: " {move || selected_disks.get().len()} " disk(s)"
                    </p>
                    <p>
                        "Selected Profile: "
                        {move || match selected_profile.get() {
                            Some(profile) => profile.name,
                            None => "None".to_string()
                        }}
                    </p>
                </div>

                <div class="erasure-buttons">
                    <button
                        class="start-erasure-btn"
                        disabled=move || !can_start_erasure()
                        on:click=start_erasure
                    >
                        "Start Erasure"
                    </button>
                </div>
            </div>

            // Progress table
            <div class="progress-section" class:hidden=move || erasure_tasks.get().is_empty()>
                <h3>"Erasure Progress"</h3>
                <table class="progress-table">
                    <thead>
                        <tr>
                            <th>"Disk"</th>
                            <th>"Device Path"</th>
                            <th>"Status"</th>
                            <th>"Progress"</th>
                            <th>"Speed"</th>
                            <th>"Stop"</th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || erasure_tasks.get()
                            key=|task| task.clone()
                            children=move |task: ErasureTask| {
                                let dev_path_str = task.disk.dev_path.to_string_lossy().to_string();
                                view! {
                                    <tr class=format!("task-{}", task.status)>
                                        <td>{task.disk.name.clone()}</td>
                                        <td>{dev_path_str}</td>
                                        <td class=format!("status-{}", task.status)>
                                            {format!("{}", task.status)}
                                        </td>
                                        <td>
                                            <div class="progress-container">
                                                <div class="progress-bar">
                                                    <div
                                                        class="progress-fill"
                                                        style=format!("width: {}%", task.progress)
                                                    ></div>
                                                </div>
                                                <span class="progress-text">{task.progress}"%"</span>
                                            </div>
                                        </td>
                                        <td>
                                            {task
                                                .current_speed_bps
                                                .map(|speed| format!("{}/s", format_size(speed)))
                                                .unwrap_or_else(|| "-".to_string())}
                                        </td>
                                        <td>
                                            <button
                                                class="stop-erasure-btn"
                                                disabled={task.status != shared_types::ErasureStatus::InProgress}
                                                on:click={
                                                    let disk_path = task.disk.dev_path.clone();
                                                    move |_| stop_erasure(disk_path.clone())
                                                }
                                            >
                                                "Stop Erasure"
                                            </button>
                                        </td>
                                    </tr>
                                }
                            }
                        />
                    </tbody>
                </table>
            </div>
        </div>
    }
}
