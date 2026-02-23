use serde_json::json;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "dialog"])]
    async fn open(options: JsValue) -> JsValue;
}

// Utility function to format bytes to human-readable size
pub fn format_size(size: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if size >= TB {
        format!("{:.2} TB", size as f64 / TB as f64)
    } else if size >= GB {
        format!("{:.2} GB", size as f64 / GB as f64)
    } else if size >= MB {
        format!("{:.2} MB", size as f64 / MB as f64)
    } else if size >= KB {
        format!("{:.2} KB", size as f64 / KB as f64)
    } else {
        format!("{} bytes", size)
    }
}

// Helper function to open Tauri file dialog and handle file selection
#[allow(dead_code)]
pub async fn select_file_path(title: &str, filters: Vec<(&str, Vec<&str>)>) -> Option<String> {
    let filters_json = filters
        .into_iter()
        .map(|(name, extensions)| {
            json!({
                "name": name,
                "extensions": extensions
            })
        })
        .collect::<Vec<_>>();

    let options = json!({
        "title": title,
        "filters": filters_json,
        "multiple": false,
        "directory": false,
    });

    let options_js = serde_wasm_bindgen::to_value(&options).unwrap();
    match serde_wasm_bindgen::from_value::<Option<String>>(open(options_js).await) {
        Ok(path) => path,
        Err(_) => None,
    }
}
