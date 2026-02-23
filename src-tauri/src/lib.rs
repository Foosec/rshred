mod commands;
use crate::commands::disks::{cmd_erase_disk, cmd_stop_erase_disk, disks};
use crate::commands::profiles::{create_profile, delete_profile, get_profiles, update_profile};
use crate::commands::tasks::{
    get_tasks_db_path, list_past_erasure_tasks, set_tasks_db_path,
    upsert_erasure_task,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            disks,
            cmd_erase_disk,
            cmd_stop_erase_disk,
            create_profile,
            update_profile,
            delete_profile,
            get_profiles,
            upsert_erasure_task,
            list_past_erasure_tasks,
            get_tasks_db_path,
            set_tasks_db_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
