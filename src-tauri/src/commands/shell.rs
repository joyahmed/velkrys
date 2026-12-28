use crate::core::shell::{self, DriveInfo, KnownFolder};

/// ⚠️ Counts, not paths (A.4). These two return a bare `Vec`, so they have no way to say
/// "the call failed" — an empty list is all the frontend ever sees, and This PC rendering
/// nothing is what that looks like. Until the shape changes, the log is the only place the
/// difference between "none" and "could not ask" can show up.
#[tauri::command(async)]
pub fn drives() -> Vec<DriveInfo> {
    let d = shell::drives();
    log::info!("drives: {} drive(s)", d.len());
    d
}

#[tauri::command(async)]
pub fn known_folders() -> Vec<KnownFolder> {
    let profile = shell::user_profile();
    if profile.is_none() {
        log::error!(
            "known_folders: no user profile — {} will have no folders",
            shell::THIS_PC_LABEL
        );
    }
    let f = profile
        .map(|p| shell::known_folders(&p))
        .unwrap_or_default();
    log::info!("known_folders: {} folder(s)", f.len());
    f
}

/// The known folders this account does not have yet (Linux; empty elsewhere). Only looks.
#[tauri::command(async)]
pub fn missing_known_folders() -> Vec<KnownFolder> {
    // no profile is already an error line in `known_folders`
    let f = shell::user_profile()
        .map(|p| shell::missing_known_folders(&p))
        .unwrap_or_default();
    let keys: Vec<_> = f.iter().map(|f| f.key).collect();
    log::info!("missing_known_folders: {} folder(s) {keys:?}", f.len());
    f
}

/// Creates one missing known folder and answers its path. ⛔ Takes a key, never a path.
#[tauri::command(async)]
pub fn create_known_folder(key: String) -> Result<String, String> {
    let profile = shell::user_profile().ok_or("There is no home folder to create it in")?;
    let made = shell::create_known_folder(&profile, &key);
    // the error text holds the path, so the log says only which one (A.4)
    match &made {
        Ok(_) => log::info!("create_known_folder: {key:?} is there"),
        Err(_) => log::warn!("create_known_folder: {key:?} could not be created"),
    }
    made
}

/// The OneDrive root, when the client is set up and its folder exists.
#[tauri::command(async)]
pub fn one_drive_root() -> Option<String> {
    shell::one_drive_root()
}

#[tauri::command(async)]
pub fn user_profile() -> Option<String> {
    shell::user_profile().map(|p| p.to_string_lossy().into_owned())
}
