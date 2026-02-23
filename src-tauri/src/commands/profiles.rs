use shared_types::{ErasureProfile, ProfileError};
use std::fs;
use std::path::PathBuf;

fn storage_dir() -> Result<PathBuf, tauri::Error> {
    let home = home::home_dir().ok_or_else(|| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            "Failed to get home directory".into(),
        )))
    })?;
    let dir = home.join(".rshred/erasure_profiles");
    fs::create_dir_all(&dir).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })?;
    Ok(dir)
}

fn profile_path(name: &str) -> Result<PathBuf, tauri::Error> {
    Ok(storage_dir()?.join(format!("{name}.json")))
}

fn write_profile(profile: &ErasureProfile) -> Result<(), tauri::Error> {
    let path = profile_path(&profile.name)?;
    let data = serde_json::to_string_pretty(profile).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::SerializationError(
            e.to_string(),
        )))
    })?;
    fs::write(&path, data).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })
}

#[tauri::command]
pub fn create_profile(profile: ErasureProfile) -> Result<(), tauri::Error> {
    if profile.name.is_empty() {
        return Err(tauri::Error::from(anyhow::Error::msg(
            ProfileError::InvalidName.to_string(),
        )));
    }
    write_profile(&ErasureProfile::new(
        profile.name.clone(),
        profile.description.clone(),
        profile.steps.clone(),
    ))
}

#[tauri::command]
pub fn delete_profile(name: String) -> Result<(), tauri::Error> {
    let path = profile_path(&name)?;
    fs::remove_file(&path).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })
}

#[tauri::command]
pub fn update_profile(profile: ErasureProfile) -> Result<(), tauri::Error> {
    write_profile(&profile)
}

#[tauri::command]
pub fn get_profiles() -> Result<Vec<ErasureProfile>, tauri::Error> {
    let dir = match storage_dir() {
        Ok(d) => d,
        Err(_) => return Ok(Vec::new()),
    };
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut profiles = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| {
        tauri::Error::from(anyhow::Error::msg(ProfileError::StorageError(
            e.to_string(),
        )))
    })? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
            if let Ok(contents) = fs::read_to_string(&path) {
                if let Ok(profile) = serde_json::from_str::<ErasureProfile>(&contents) {
                    profiles.push(profile);
                }
            }
        }
    }
    Ok(profiles)
}
