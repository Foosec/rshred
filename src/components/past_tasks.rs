use handlebars::Handlebars;
use crate::utils::format_size;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::html;
use serde_json::json;
use shared_types::ErasureTask;
use std::collections::HashSet;
use web_sys::window;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> JsValue;
}

const REPORT_TEMPLATE_KEY: &str = "rshred.reportTemplate.v1";

fn load_report_template() -> Option<String> {
    let storage = window()?.local_storage().ok().flatten()?;
    storage
        .get_item(REPORT_TEMPLATE_KEY)
        .ok()
        .flatten()
        .filter(|value| !value.trim().is_empty())
}

fn save_report_template(template: &str) {
    if let Some(storage) = window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(REPORT_TEMPLATE_KEY, template);
    }
}

fn default_template() -> String {
    "<!doctype html>
<html>
    <head>
        <meta charset=\"utf-8\" />
        <title>Erasure Report</title>
        <style>
            body { font-family: Arial, sans-serif; margin: 24px; color: #222; }
            h1 { margin-bottom: 4px; }
            .muted { color: #666; margin-top: 0; }
            .grid { display: grid; grid-template-columns: 180px 1fr; row-gap: 8px; column-gap: 12px; margin-top: 20px; }
            .k { font-weight: bold; }
            .ok { color: #2e7d32; font-weight: bold; }
            .bad { color: #c62828; font-weight: bold; }
            .warn { color: #ef6c00; font-weight: bold; }
            hr { margin: 20px 0; }
        </style>
    </head>
    <body>
        <h1 style='text-align:center;'>Disk Erasure Report</h1>
        <table border='1' cellspacing='0' cellpadding='6' width='100%'>
            <thead>
                <tr>
                    <th>Disk</th>
                    <th>Serial</th>
                    <th>Path</th>
                    <th>Size</th>
                    <th>Status</th>
                    <th>Avg Speed</th>
                    <th>Started</th>
                    <th>Ended</th>
                </tr>
            </thead>
            <tbody>
                {{#each tasks}}
                <tr>
                    <td>{{disk_name}}</td>
                    <td>{{disk_serial}}</td>
                    <td>{{disk_path}}</td>
                    <td>{{disk_size}}</td>
                    <td>{{status}}</td>
                    <td>{{average_speed}}</td>
                    <td>{{start_time}}</td>
                    <td>{{end_time}}</td>
                </tr>
                {{/each}}
            </tbody>
        </table>
    </body>
</html>"
    .to_string()
}

fn task_template_value(task: &ErasureTask) -> serde_json::Value {
    let serial = task.disk.serial.clone().unwrap_or_else(|| "-".to_string());
    let end_time = task
    .end_time
    .map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string())
    .unwrap_or_else(|| "-".to_string());
    let disk_size = format_size(task.disk.size);

    let total_passes: u64 = task
        .profile
        .steps
        .iter()
        .map(|step| step.passes as u64)
        .sum::<u64>()
        .max(1);
    let planned_bytes = task.disk.size.saturating_mul(total_passes);
    let processed_bytes = planned_bytes.saturating_mul(task.progress as u64) / 100;

    let average_speed_bps = task.end_time.and_then(|end_time| {
        let elapsed_ms = (end_time - task.start_time).num_milliseconds();
        if elapsed_ms <= 0 || processed_bytes == 0 {
            return None;
        }
        let elapsed_secs = elapsed_ms as f64 / 1000.0;
        Some((processed_bytes as f64 / elapsed_secs) as u64)
    });
    let average_speed = average_speed_bps
        .map(|bps| format!("{}/s", format_size(bps)))
        .unwrap_or_else(|| "-".to_string());

    json!({
        "task_id": task.id,
        "disk_name": task.disk.name,
        "disk_serial": serial,
        "disk_path": task.disk.dev_path.to_string_lossy().to_string(),
        "disk_size": disk_size,
        "disk_size_bytes": task.disk.size,
        "profile_name": task.profile.name,
        "status": format!("{}", task.status),
        "start_time": task.start_time.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
        "end_time": end_time,
        "progress": task.progress,
        "average_speed": average_speed,
        "average_speed_bps": average_speed_bps,
    })
}

fn render_template(template: &str, tasks: &[ErasureTask]) -> Result<String, String> {
    let effective_task = tasks.first();
    let task_values = tasks
        .iter()
        .map(task_template_value)
        .collect::<Vec<_>>();

    let mut context = json!({
        "tasks": task_values,
    });

    if let Some(task) = effective_task {
        if let (Some(context_map), Some(task_map)) = (
            context.as_object_mut(),
            task_template_value(task).as_object(),
        ) {
            for (key, value) in task_map {
                context_map.insert(key.clone(), value.clone());
            }
        }
    }

    let reg = Handlebars::new();
    reg.render_template(template, &context)
        .map_err(|e| e.to_string())
}

#[component]
pub fn PastTasks(refresh_nonce: ReadSignal<u64>) -> impl IntoView {
    let (tasks, set_tasks) = signal::<Vec<ErasureTask>>(vec![]);
    let (checked_task_ids, set_checked_task_ids) = signal::<HashSet<String>>(HashSet::new());
    let (template, set_template) = signal(default_template());
    let (db_path_input, set_db_path_input) = signal(String::new());
    let preview_frame = NodeRef::<html::Iframe>::new();

    if let Some(saved) = load_report_template() {
        set_template.set(saved);
    }

    Effect::new(move |_| {
        let current = template.get();
        save_report_template(&current);
    });

    let selected_tasks_for_pdf = move || {
        let checked = checked_task_ids.get();
        tasks.get()
            .into_iter()
            .filter(|task| checked.contains(&task.id))
            .collect::<Vec<_>>()
    };

    let rendered_html = move || {
        let selected_for_pdf = selected_tasks_for_pdf();

        if selected_for_pdf.is_empty() {
            return "<html><body style=\"font-family: Arial, sans-serif; padding: 24px; color: #666;\">Select one or more tasks with checkboxes to preview and generate a PDF report.</body></html>".to_string();
        }

        match render_template(&template.get(), &selected_for_pdf) {
            Ok(html) => html,
            Err(err) => format!(
                "<html><body style=\"font-family: monospace; white-space: pre-wrap; padding: 24px; color: #c62828;\">Template error:\n{}</body></html>",
                err
            ),
        }
    };

    let load_tasks = move || {
        spawn_local(async move {
            let args = serde_wasm_bindgen::to_value(&json!({ "limit": 100_u32 })).unwrap();
            let result = invoke("list_past_erasure_tasks", args).await;
            if let Ok(items) = serde_wasm_bindgen::from_value::<Vec<ErasureTask>>(result) {
                let available_ids = items.iter().map(|t| t.id.clone()).collect::<HashSet<_>>();
                set_checked_task_ids.update(|checked| {
                    checked.retain(|id| available_ids.contains(id));
                });
                set_tasks.set(items);
            }
        });
    };

    let load_db_path = move || {
        spawn_local(async move {
            let result = invoke("get_tasks_db_path", JsValue::NULL).await;
            if let Ok(path) = serde_wasm_bindgen::from_value::<String>(result) {
                set_db_path_input.set(path);
            }
        });
    };

    Effect::new(move |_| {
        let _ = refresh_nonce.get();
        load_tasks();
    });

    Effect::new(move |_| {
        load_db_path();
    });

    view! {
        <div class="section">
            <h2>"Past Tasks"</h2>
            <div class="db-path-controls">
                <label for="tasks-db-path">"Tasks DB file:"</label>
                <input
                    id="tasks-db-path"
                    type="text"
                    prop:value=move || db_path_input.get()
                    on:input=move |ev| set_db_path_input.set(event_target_value(&ev))
                />
                <button on:click=move |_| {
                    spawn_local(async move {
                        let args = serde_wasm_bindgen::to_value(&json!({
                            "options": {
                                "directory": false,
                                "multiple": false,
                                "title": "Select tasks database file"
                            }
                        })).unwrap();
                        let result = invoke("plugin:dialog|open", args).await;
                        if let Ok(Some(path)) = serde_wasm_bindgen::from_value::<Option<String>>(result) {
                            set_db_path_input.set(path);
                        }
                    });
                }>
                    "Browse"
                </button>
                <button on:click=move |_| {
                    let path = db_path_input.get_untracked();
                    spawn_local(async move {
                        let args = serde_wasm_bindgen::to_value(&json!({ "path": path })).unwrap();
                        let result = invoke("set_tasks_db_path", args).await;
                        if let Ok(saved_path) = serde_wasm_bindgen::from_value::<String>(result) {
                            set_db_path_input.set(saved_path);
                            load_tasks();
                        }
                    });
                }>
                    "Apply"
                </button>
            </div>
            <table class="progress-table">
                <thead>
                    <tr>
                        <th>"Select"</th>
                        <th>"Disk"</th>
                        <th>"Serial"</th>
                        <th>"Path"</th>
                        <th>"Profile"</th>
                        <th>"Started"</th>
                        <th>"Ended"</th>
                        <th>"Status"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || tasks.get()
                        key=|task| task.id.clone()
                        children=move |task: ErasureTask| {
                            view! {
                                <tr class=format!("task-{}", task.status)>
                                    <td>
                                        <input
                                            type="checkbox"
                                            prop:checked={
                                                let id = task.id.clone();
                                                move || checked_task_ids.with(|checked| checked.contains(&id))
                                            }
                                            on:change={
                                                let id = task.id.clone();
                                                move |_| {
                                                    set_checked_task_ids.update(|checked| {
                                                        if checked.contains(&id) {
                                                            checked.remove(&id);
                                                        } else {
                                                            checked.insert(id.clone());
                                                        }
                                                    });
                                                }
                                            }
                                        />
                                    </td>
                                    <td>{task.disk.name.clone()}</td>
                                    <td>{task.disk.serial.clone().unwrap_or_else(|| "-".to_string())}</td>
                                    <td>{task.disk.dev_path.to_string_lossy().to_string()}</td>
                                    <td>{task.profile.name.clone()}</td>
                                    <td>{task.start_time.format("%Y-%m-%d %H:%M:%S").to_string()}</td>
                                    <td>
                                        {task
                                            .end_time
                                            .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                                            .unwrap_or_else(|| "-".to_string())}
                                    </td>
                                    <td class=format!("status-{}", task.status)>{format!("{}", task.status)}</td>
                                </tr>
                            }
                        }
                    />
                </tbody>
            </table>

            <div class="report-designer section">
                <h3>"Report Designer"</h3>
                <div class="report-designer-actions">
                    <button
                        on:click=move |_| {
                            if let Some(frame) = preview_frame.get() {
                                if let Some(frame_window) = frame.content_window() {
                                    let _ = frame_window.focus();
                                    let _ = frame_window.print();
                                } else {
                                    leptos::logging::log!("Failed to print: report preview window unavailable");
                                }
                            } else {
                                leptos::logging::log!("Failed to print: report preview frame unavailable");
                            }
                        }
                        disabled=move || checked_task_ids.with(|checked| checked.is_empty())
                    >
                        "Generate PDF"
                    </button>
                    <span class="report-designer-hint">
                        "Use placeholders like {{task_id}}, {{disk_name}}, {{disk_size}}, {{average_speed}} (from the first selected task), and loops like {{#each tasks}}...{{disk_name}}...{{/each}} for all selected tasks"
                    </span>
                </div>
                <div class="report-designer-grid">
                    <textarea
                        class="report-template-input"
                        prop:value=move || template.get()
                        on:input=move |ev| set_template.set(event_target_value(&ev))
                    />
                    <iframe
                        class="report-preview-frame"
                        node_ref=preview_frame
                        srcdoc=move || rendered_html()
                    ></iframe>
                </div>
            </div>
        </div>
    }
}
