use std::fs;
use std::path::PathBuf;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use shared_types::{ErasureStatus, ErasureTask, ProfileError};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AppConfig {
    tasks_db_path: Option<String>,
}

fn app_dir() -> Result<PathBuf, tauri::Error> {
    let home = home::home_dir().ok_or_else(|| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            "Failed to get home directory".into(),
        )))
    })?;
    let dir = home.join(".rshred");
    fs::create_dir_all(&dir).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })?;
    Ok(dir)
}

fn config_path() -> Result<PathBuf, tauri::Error> {
    Ok(app_dir()?.join("config.json"))
}

fn load_config() -> Result<AppConfig, tauri::Error> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(AppConfig::default());
    }

    let raw = fs::read_to_string(&path).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })?;

    serde_json::from_str(&raw).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::SerializationError(
            e.to_string(),
        )))
    })
}

fn save_config(config: &AppConfig) -> Result<(), tauri::Error> {
    let path = config_path()?;
    let raw = serde_json::to_string_pretty(config).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::SerializationError(
            e.to_string(),
        )))
    })?;

    fs::write(path, raw).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })
}

fn db_path() -> Result<PathBuf, tauri::Error> {
    let config = load_config()?;
    if let Some(path) = config.tasks_db_path {
        return Ok(PathBuf::from(path));
    }
    Ok(app_dir()?.join("rshred.db"))
}

fn status_key(status: &ErasureStatus) -> &'static str {
    match status {
        ErasureStatus::InProgress => "InProgress",
        ErasureStatus::Completed => "Completed",
        ErasureStatus::Failed => "Failed",
        ErasureStatus::Stopped => "Stopped",
    }
}

fn open_db() -> Result<Connection, tauri::Error> {
    let path = db_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
                e.to_string(),
            )))
        })?;
    }

    let conn = Connection::open(path).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(e.to_string())))
    })?;

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS erasure_tasks (
            id TEXT PRIMARY KEY,
            disk_serial TEXT,
            task_json TEXT NOT NULL,
            status TEXT NOT NULL,
            start_time TEXT NOT NULL,
            end_time TEXT,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_erasure_tasks_status ON erasure_tasks(status);
        CREATE INDEX IF NOT EXISTS idx_erasure_tasks_start_time ON erasure_tasks(start_time DESC);
        ",
    )
    .map_err(|e| tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(e.to_string()))))?;

    if let Err(err) = conn.execute("ALTER TABLE erasure_tasks ADD COLUMN disk_serial TEXT", []) {
        let err_msg = err.to_string();
        if !err_msg.contains("duplicate column name") {
            return Err(tauri::Error::from(anyhow::Error::msg(
                ProfileError::StorageError(err_msg),
            )));
        }
    }

    Ok(conn)
}

#[tauri::command]
pub fn get_tasks_db_path() -> Result<String, tauri::Error> {
    Ok(db_path()?.to_string_lossy().to_string())
}

#[tauri::command]
pub fn set_tasks_db_path(path: String) -> Result<String, tauri::Error> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(tauri::Error::from(anyhow::Error::msg(
            ProfileError::StorageError("Database path cannot be empty".to_string()),
        )));
    }

    let path_buf = PathBuf::from(trimmed);
    if let Some(parent) = path_buf.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
                e.to_string(),
            )))
        })?;
    }

    let mut config = load_config()?;
    config.tasks_db_path = Some(path_buf.to_string_lossy().to_string());
    save_config(&config)?;

    let _ = open_db()?;
    Ok(path_buf.to_string_lossy().to_string())
}

// The function pick_tasks_db_path has been removed as part of the patch.

#[tauri::command]
pub fn upsert_erasure_task(task: ErasureTask) -> Result<(), tauri::Error> {
    let conn = open_db()?;
    let task_json = serde_json::to_string(&task).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::SerializationError(
            e.to_string(),
        )))
    })?;
    let disk_serial = task.disk.serial.clone();
    let now = chrono::Utc::now().to_rfc3339();
    let end_time = task.end_time.map(|dt| dt.to_rfc3339());

    conn.execute(
        "
        INSERT INTO erasure_tasks (id, disk_serial, task_json, status, start_time, end_time, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(id) DO UPDATE SET
            disk_serial = excluded.disk_serial,
            task_json = excluded.task_json,
            status = excluded.status,
            start_time = excluded.start_time,
            end_time = excluded.end_time,
            updated_at = excluded.updated_at
        ",
        params![
            task.id,
            disk_serial,
            task_json,
            status_key(&task.status),
            task.start_time.to_rfc3339(),
            end_time,
            now,
        ],
    )
    .map_err(|e| tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(e.to_string()))))?;

    Ok(())
}

#[tauri::command]
pub fn list_past_erasure_tasks(limit: Option<u32>) -> Result<Vec<ErasureTask>, tauri::Error> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare(
            "
            SELECT task_json
            FROM erasure_tasks
            WHERE status != 'InProgress'
            ORDER BY start_time DESC
            LIMIT ?1
            ",
        )
        .map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
                e.to_string(),
            )))
        })?;

    let rows = stmt
        .query_map(params![limit.unwrap_or(100)], |row| row.get::<_, String>(0))
        .map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
                e.to_string(),
            )))
        })?;

    let mut tasks = Vec::new();
    for row in rows {
        let json = row.map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
                e.to_string(),
            )))
        })?;
        let task: ErasureTask = serde_json::from_str(&json).map_err(|e| {
            tauri::Error::from(anyhow::Error::msg(ProfileError::SerializationError(
                e.to_string(),
            )))
        })?;
        tasks.push(task);
    }

    Ok(tasks)
}
