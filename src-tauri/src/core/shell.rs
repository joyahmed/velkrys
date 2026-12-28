//! What the sidebar needs from the OS: the user's known folders and the mounted drives.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::core::drive::DriveType;
use crate::core::net_name::{self, Mapped};
use crate::core::places_unix::DriveRoot;

/// What the place that holds the known folders and the drives is called on this OS: Joy's
/// decision of 2026-09-25 (plan 10, B.2). ⛔ A display label only. Its key is `this-pc` on every
/// platform, in the type, in `settings.json` (`startPlace`, `sidebarCollapsed`) and in the
/// palette (B.2.1), and the frontend's parser accepts all three spellings (B.2.2).
pub const THIS_PC_LABEL: &str = if cfg!(windows) {
    "This PC"
} else if cfg!(target_os = "macos") {
    "This Mac"
} else {
    "This Computer"
};

/// The OS-dependent facts the frontend needs before its first line runs, as a script Tauri
/// injects into every window ahead of the page (plan 10, B.2.3). ⭐ Rust sends the label, not
/// just the platform, so the strings stay owned here like `KnownFolder.label`; and an init
/// script rather than a command, because `paletteActions` and `PLACE_LABEL` are evaluated at
/// import time — an awaited answer would arrive after them.
pub fn platform_init_script() -> String {
    let facts = serde_json::json!({
        "os": std::env::consts::OS,
        "thisPcLabel": THIS_PC_LABEL,
        // which store this build ships through (plan 22): Settings hides what the store breaks
        "channel": crate::core::channel::CURRENT.as_str(),
        // whether this build updates itself (plan 22.5): false hides every update line
        "updater": crate::core::channel::UPDATER,
        // whether this build reads RAR (cargo feature `rar`, plan 16 phase 5): false keeps every
        // RAR row off, so a distro build without UnRAR never offers what it cannot do
        "rar": cfg!(feature = "rar"),
    });
    format!("window.__VELKRYS_PLATFORM__ = Object.freeze({facts});")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KnownFolder {
    /// Stable id the frontend maps to an icon: "desktop", "downloads", …
    pub key: &'static str,
    pub label: &'static str,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    /// `C:\` on Windows; `/` or `/Volumes/<name>` on macOS; `/`, `/media/<user>/<name>`,
    /// `/run/media/<user>/<name>` or `/mnt/<name>` on Linux.
    pub path: String,
    /// Volume label, "Local Disk" when the volume has none (Windows). Off Windows: the mount
    /// point's last component, and for `/` the boot volume's own name (macOS) or
    /// "File System" (Linux).
    pub label: String,
    /// `None` when the OS would not say (a failed `statvfs` / `GetDiskFreeSpaceExW`): unknown is
    /// not zero, and the frontend shows no caption and no bar for it (plan 10, B.2.4).
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
    /// A network share (SMB, AFP, NFS, WebDAV, sshfs ...). Never measured: its sizes are `None`
    /// and nothing walks it until the person opens it - touching it is what makes macOS ask
    /// "Velkrys would like to access files on a network volume" (`core/mounts.rs`). Always
    /// `false` on Windows.
    pub network: bool,
    /// What kind of drive it is (plan 23). `unknown` for a drive that did not answer in time.
    pub drive_type: DriveType,
    /// `NTFS`, `FAT32`, `exFAT`, `apfs`, `ext4` … as the OS spells it; `None` when it would not
    /// say (unknown is not "").
    pub file_system: Option<String>,
    /// Whether the menu offers Rename (`drive::can_rename`).
    pub can_rename: bool,
    /// Whether the menu offers Eject (`drive::ejectable`).
    pub ejectable: bool,
}

/// What asking a volume gives (`volume_info` and the per-OS refinements).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Volume {
    pub label: String,
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
    pub file_system: Option<String>,
    pub drive_type: DriveType,
}

impl Volume {
    /// A volume known only by its label and sizes: type `Fixed` until the OS says otherwise.
    #[cfg_attr(windows, allow(dead_code))]
    fn plain(label: String, total_bytes: Option<u64>, free_bytes: Option<u64>) -> Self {
        Self {
            label,
            total_bytes,
            free_bytes,
            file_system: None,
            drive_type: DriveType::Fixed,
        }
    }
}

/// `(key, label, folder under the profile)`. ⛔ The key is persisted (`hiddenKnownFolders`) and
/// mirrored as `KnownFolderKey`, so it never changes per platform; only the label and the
/// folder do — macOS calls Videos `Movies` (plan 10, B.2.5).
const KNOWN: [(&str, &str, &str); 6] = [
    ("desktop", "Desktop", "Desktop"),
    ("downloads", "Downloads", "Downloads"),
    ("documents", "Documents", "Documents"),
    ("pictures", "Pictures", "Pictures"),
    ("music", "Music", "Music"),
    #[cfg(not(target_os = "macos"))]
    ("videos", "Videos", "Videos"),
    #[cfg(target_os = "macos")]
    ("videos", "Movies", "Movies"),
];

/// The user's known folders, asked of the shell (`SHGetKnownFolderPath`) so a redirected
/// Documents (OneDrive Known Folder Move) resolves to where it really is; `USERPROFILE\<name>`
/// when the shell has no answer. On Linux the "shell" is `~/.config/user-dirs.dirs`, whose
/// names are localised; on macOS the folders are fixed English names under `$HOME`. Only
/// folders that exist are listed.
pub fn known_folders(profile: &Path) -> Vec<KnownFolder> {
    known_folders_with(profile, user_dirs_lookup(profile))
}

/// The known folders this account does not have yet, so the Linux sidebar can show them dimmed
/// and offer to make them. A fresh Ubuntu has no Music until something creates it, while Windows
/// and macOS always make all six, so this is empty there. A folder switched off in
/// `user-dirs.dirs` is gone on purpose, so it is not missing. ⛔ Only looks: it creates nothing.
pub fn missing_known_folders(profile: &Path) -> Vec<KnownFolder> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    missing_with(profile, user_dirs_lookup(profile), &switched_off(profile))
}

/// Makes one missing known folder and answers its path. ⛔ By key, never by path: the page can
/// only name one of `KNOWN`, and where that key leads is decided here. Linux only.
pub fn create_known_folder(profile: &Path, key: &str) -> Result<String, String> {
    if !cfg!(target_os = "linux") {
        return Err("Creating a known folder is only for Linux".into());
    }
    create_with(profile, key, user_dirs_lookup(profile))
}

/// Where this OS says a known folder is, by key; `None` means "the usual name in the profile".
#[cfg(target_os = "linux")]
fn user_dirs_lookup(profile: &Path) -> impl Fn(&'static str) -> Option<PathBuf> {
    let dirs = read_user_dirs(profile);
    move |key| {
        dirs.iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, p)| p.clone())
    }
}

/// The keys the person switched off in `user-dirs.dirs` (`XDG_VIDEOS_DIR="$HOME/"`).
#[cfg(target_os = "linux")]
fn switched_off(profile: &Path) -> Vec<&'static str> {
    read_user_dirs(profile)
        .into_iter()
        .filter(|(_, path)| path.is_none())
        .map(|(key, _)| key)
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn switched_off(_profile: &Path) -> Vec<&'static str> {
    Vec::new()
}

#[cfg(not(target_os = "linux"))]
fn user_dirs_lookup(_profile: &Path) -> impl Fn(&'static str) -> Option<PathBuf> {
    shell_known_folder
}

/// `$XDG_CONFIG_HOME/user-dirs.dirs` (else `~/.config/…`), parsed. Empty when it is missing,
/// so every folder falls back to its English name under `$HOME` — and is still listed only if
/// that exists.
#[cfg(target_os = "linux")]
fn read_user_dirs(home: &Path) -> Vec<(&'static str, Option<PathBuf>)> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    match std::fs::read_to_string(config.join("user-dirs.dirs")) {
        Ok(text) => crate::core::places_unix::parse_user_dirs(&text, home),
        Err(e) => {
            log::info!("known_folders: no user-dirs.dirs ({e}); using the English names");
            Vec::new()
        }
    }
}

/// Every known folder with the place it should be, whether or not it is there. The lookup is
/// injected so a test can run against a scratch profile.
fn resolve_known(
    profile: &Path,
    lookup: impl Fn(&'static str) -> Option<PathBuf>,
) -> impl Iterator<Item = (KnownFolder, PathBuf)> {
    let profile = profile.to_path_buf();
    KNOWN.iter().map(move |&(key, label, dir)| {
        let path = lookup(key).unwrap_or_else(|| profile.join(dir));
        let folder = KnownFolder {
            key,
            label,
            path: path.to_string_lossy().into_owned(),
        };
        (folder, path)
    })
}

fn known_folders_with(
    profile: &Path,
    lookup: impl Fn(&'static str) -> Option<PathBuf>,
) -> Vec<KnownFolder> {
    resolve_known(profile, lookup)
        .filter(|(_, path)| path.is_dir())
        .map(|(folder, _)| folder)
        .collect()
}

fn missing_with(
    profile: &Path,
    lookup: impl Fn(&'static str) -> Option<PathBuf>,
    off: &[&str],
) -> Vec<KnownFolder> {
    resolve_known(profile, lookup)
        .filter(|(folder, path)| !path.is_dir() && !off.contains(&folder.key))
        .map(|(folder, _)| folder)
        .collect()
}

fn create_with(
    profile: &Path,
    key: &str,
    lookup: impl Fn(&'static str) -> Option<PathBuf>,
) -> Result<String, String> {
    let (folder, path) = resolve_known(profile, lookup)
        .find(|(folder, _)| folder.key == key)
        .ok_or("Not a known folder")?;
    let made = if really_under(profile, &path) {
        std::fs::create_dir_all(&path)
    } else {
        // Outside the home, one level only: the parents of `/media/alex/Disk/Music` are a disk
        // that is not plugged in, and making them would fill its mount point.
        std::fs::create_dir(&path)
    };
    match made {
        Ok(()) => Ok(folder.path),
        // someone else made it first, or it was there all along
        Err(_) if path.is_dir() => Ok(folder.path),
        Err(e) => Err(format!("Could not create {}: {e}", folder.path)),
    }
}

/// Whether creating `path` with its parents stays inside `home`. A `starts_with` on the text is
/// not enough: `$HOME/../../srv/x` and a link in the home that leads to another disk both pass
/// it. So a path with `..` is refused, and the nearest parent that exists is asked where it
/// really is.
fn really_under(home: &Path, path: &Path) -> bool {
    use std::path::Component;
    if path.components().any(|c| c == Component::ParentDir) {
        return false;
    }
    let Ok(home) = home.canonicalize() else {
        return false;
    };
    path.ancestors()
        .find(|p| p.exists())
        .and_then(|p| p.canonicalize().ok())
        .is_some_and(|p| p.starts_with(&home))
}

#[cfg(windows)]
pub fn user_profile() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// ⛔ `USERPROFILE` does not exist off Windows; `HOME` is the same thing (plan 10, B.1).
#[cfg(not(windows))]
pub fn user_profile() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The OneDrive root when the client is set up: the `OneDrive` environment variable, else
/// `HKCU\Software\Microsoft\OneDrive\UserFolder`; only if the folder exists.
pub fn one_drive_root() -> Option<String> {
    let from_env = std::env::var_os("OneDrive").map(PathBuf::from);
    let from_registry = || {
        crate::core::registry::read_sz("Software\\Microsoft\\OneDrive", "UserFolder")
            .ok()
            .flatten()
            .map(PathBuf::from)
    };
    from_env
        .or_else(from_registry)
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn shell_known_folder(key: &'static str) -> Option<PathBuf> {
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
        FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };

    let id: &GUID = match key {
        "desktop" => &FOLDERID_Desktop,
        "downloads" => &FOLDERID_Downloads,
        "documents" => &FOLDERID_Documents,
        "pictures" => &FOLDERID_Pictures,
        "music" => &FOLDERID_Music,
        "videos" => &FOLDERID_Videos,
        _ => return None,
    };
    let mut out: *mut u16 = std::ptr::null_mut();
    // SAFETY: `id` is a static GUID; a null token means the current user; `out` receives a
    // CoTaskMem string we free below on every path.
    let hr =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, std::ptr::null_mut(), &mut out) };
    if hr < 0 || out.is_null() {
        return None;
    }
    // SAFETY: on success `out` is a NUL-terminated UTF-16 string owned by us until freed.
    let path = unsafe {
        let mut len = 0usize;
        while *out.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(out, len));
        CoTaskMemFree(out.cast());
        s
    };
    Some(PathBuf::from(path))
}

/// macOS has no lookup worth asking: the folders are `~/Desktop` … `~/Movies`, in English
/// whatever the system language (Finder localises only their display names).
#[cfg(not(any(windows, target_os = "linux")))]
fn shell_known_folder(_key: &'static str) -> Option<PathBuf> {
    None
}

/// Past this, a drive letter is the reason This PC looked broken, so it is a warning and lands
/// in a release build's log too. A healthy local disk answers in single-digit milliseconds.
const SLOW_DRIVE_MS: u128 = 2000;

/// How long the listing waits for a drive's label and sizes. A healthy disk answers in
/// milliseconds; a dead network mapping answers after the redirector's timeout (21-64 s in
/// `velkrys.log`), and C: and D: must not wait that long for it.
const DRIVE_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// What a drive that did not answer in `DRIVE_WAIT` is called when this PC has no record of a
/// share behind it (`net_name::Mapped` names those). Off Windows only a local drive is ever
/// asked, and its mount point already names it.
#[cfg(windows)]
fn unanswered_label(_root: &str, drive_type: DriveType) -> String {
    match drive_type {
        DriveType::Network | DriveType::Unknown => "Network drive".into(),
        // the same words as a drive without a label (`volume_info`)
        _ => "Local Disk".into(),
    }
}

#[cfg(not(windows))]
fn unanswered_label(root: &str, _drive_type: DriveType) -> String {
    crate::core::places_unix::mount_leaf(root)
}

/// Every mounted drive letter, with its label and sizes.
///
/// One thread per letter: a letter mapped to a share that is not there answers
/// `GetVolumeInformationW` only after the redirector's timeout (tens of seconds), and doing
/// the letters in a row made that the sum instead of the longest. Waiting for the longest still
/// held the whole sidebar for it, so the wait is now capped too (`list_drives`).
pub fn drives() -> Vec<DriveInfo> {
    list_drives(drive_list(), volume_info, known, DRIVE_WAIT)
}

/// `volume_info`'s shape: a drive's root in, what the volume says out.
type VolumeProbe = fn(&str) -> Volume;

/// What this PC knows of a drive without asking the drive itself, or the server behind it.
#[derive(Debug, Clone)]
pub struct Known {
    pub drive_type: DriveType,
    /// The share behind a mapped letter (Windows).
    pub mapped: Option<Mapped>,
}

/// `known`'s shape.
type KnownProbe = fn(&str) -> Known;

/// `Known` for the drive at `root`. Off Windows the type stays `Unknown`: `refine` finds it.
pub fn known(root: &str) -> Known {
    let mapped = net_name::mapped(root);
    #[cfg(windows)]
    let drive_type = match mapped {
        Some(_) => DriveType::Network,
        None => crate::core::drive_windows::quick_type(root),
    };
    #[cfg(not(windows))]
    let drive_type = DriveType::Unknown;
    Known { drive_type, mapped }
}

/// What a drive's thread sends: first what this PC knows by itself, then the whole row.
enum Answer {
    Known(usize, Known),
    Row(usize, DriveInfo),
}

/// The row of a drive whose volume was not asked, or did not answer in time. ⚠️ Slow is not a
/// reason to lose Rename: a hard disk that has to spin up first is still a local disk, and
/// `rename_drive` waits for it. A mapped share keeps its name and its Rename too: both live on
/// this PC, not on the server. Only a drive nothing is known of (`None`: not even its type came
/// back), or a remote letter with no share behind it, offers none.
pub fn unanswered_row(root: DriveRoot, known: Option<Known>) -> DriveInfo {
    use crate::core::drive::can_rename;
    let answered = known.is_some();
    let Known { drive_type, mapped } = known.unwrap_or(Known {
        drive_type: DriveType::Unknown,
        mapped: None,
    });
    let nameable = answered && (drive_type != DriveType::Network || mapped.is_some());
    DriveInfo {
        can_rename: nameable && can_rename(drive_type, &root.path),
        label: mapped.map_or_else(|| unanswered_label(&root.path, drive_type), |m| m.label()),
        path: root.path,
        total_bytes: None,
        free_bytes: None,
        network: root.network,
        drive_type,
        file_system: None,
        ejectable: false,
    }
}

/// The listing behind `drives`, with the probe and the wait as parameters so a test can make a
/// drive slow without a network. ⛔ It never waits more than `wait` in all: a drive that has
/// not answered by then is listed with what is known without asking it (`unanswered_row`: its
/// path, a name, sizes `None` so no bar), and its thread is left to finish on its own and
/// log how long it really took. Rows come back in the order of `roots`.
fn list_drives(
    roots: Vec<DriveRoot>,
    query: VolumeProbe,
    known: KnownProbe,
    wait: std::time::Duration,
) -> Vec<DriveInfo> {
    let deadline = std::time::Instant::now() + wait;
    let (tx, rx) = std::sync::mpsc::channel();
    for (i, root) in roots.iter().cloned().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            // ⚠️ Per letter, because the whole list is only as slow as its worst one and the
            // log could not say which. `velkrys.log` measured this call at 21 s on one cold
            // start and 64 s on another, then under a second on a third — a dead network
            // mapping waiting out the SMB redirector, intermittently. This is the line that
            // names the letter. `debug`, so a release build does not record it (A.4), and
            // because a drive letter plus a timing is diagnostic, not something to ship.
            let started = std::time::Instant::now();
            let _ = tx.send(Answer::Known(i, known(&root.path)));
            let info = describe(root, query);
            let ms = started.elapsed().as_millis();
            let root = &info.path;
            if ms > SLOW_DRIVE_MS {
                log::warn!("drives: {root} took {ms} ms to answer");
            } else {
                log::debug!("drives: {root} took {ms} ms");
            }
            // the listing may have stopped waiting for this one; then nobody receives it
            let _ = tx.send(Answer::Row(i, info));
        });
    }
    drop(tx);
    let mut answers: Vec<Option<DriveInfo>> = vec![None; roots.len()];
    let mut knowns: Vec<Option<Known>> = vec![None; roots.len()];
    let mut all_finished = false;
    while answers.iter().any(Option::is_none) {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Answer::Known(i, k)) => knowns[i] = Some(k),
            Ok(Answer::Row(i, info)) => answers[i] = Some(info),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                all_finished = true;
                break;
            }
        }
    }
    // ⚠️ A thread that panicked used to vanish here with no trace: `join().ok()` turned a dead
    // drive into one that simply was not in the list, which is the same silent-empty shape as
    // the This PC bug (`docs/plans/07`, "Found while verifying"). It still does not fail the
    // whole listing — one bad drive must not cost the sidebar every other one — but it now
    // says so. Every thread finished and this one sent nothing: a panic, not a slow drive.
    roots
        .into_iter()
        .zip(answers)
        .zip(knowns)
        .filter_map(|((root, answer), known)| match answer {
            Some(info) => Some(info),
            None if all_finished => {
                log::error!("drives: {}'s thread panicked and was dropped", root.path);
                None
            }
            None => {
                log::warn!(
                    "drives: {} did not answer in {} ms; listed without its sizes",
                    root.path,
                    wait.as_millis()
                );
                Some(unanswered_row(root, known))
            }
        })
        .collect()
}

/// One drive's row. A local one is asked for its label and sizes (`query`, which is
/// `volume_info`). A network one is not asked anything: its label is its mount point's last
/// component and its sizes are unknown, so the sidebar draws no bar for it. A `statvfs` on a
/// share is exactly what raises macOS's network-volume prompt, and on Linux it hangs on a
/// dead server. `query` is a parameter so a test can prove it is never called for a share.
fn describe(
    root: crate::core::places_unix::DriveRoot,
    query: impl FnOnce(&str) -> Volume,
) -> DriveInfo {
    use crate::core::drive::{can_rename, ejectable};
    if root.network {
        return DriveInfo {
            label: crate::core::places_unix::mount_leaf(&root.path),
            can_rename: can_rename(DriveType::Network, &root.path),
            ejectable: false,
            drive_type: DriveType::Network,
            file_system: root.fstype.clone(),
            path: root.path,
            total_bytes: None,
            free_bytes: None,
            network: true,
        };
    }
    let mut volume = query(&root.path);
    refine(&root, &mut volume);
    // a remote letter with no share path behind it (some file system drivers) has nowhere to keep
    // a name
    let nameable =
        volume.drive_type != DriveType::Network || net_name::mapped(&root.path).is_some();
    DriveInfo {
        can_rename: nameable && can_rename(volume.drive_type, &root.path),
        ejectable: ejectable(volume.drive_type, &root.path),
        path: root.path,
        label: volume.label,
        total_bytes: volume.total_bytes,
        free_bytes: volume.free_bytes,
        network: false,
        drive_type: volume.drive_type,
        file_system: volume.file_system,
    }
}

/// What only the mount table, sysfs or `diskutil` know (the type, the file system, a Linux
/// label): Windows' probe already answered all of it.
#[cfg(windows)]
fn refine(_root: &crate::core::places_unix::DriveRoot, _volume: &mut Volume) {}

#[cfg(target_os = "linux")]
fn refine(root: &crate::core::places_unix::DriveRoot, volume: &mut Volume) {
    let d = crate::core::drive_linux::details(
        &root.path,
        root.source.as_deref(),
        root.fstype.as_deref(),
        &volume.label,
    );
    volume.label = d.label;
    volume.file_system = d.file_system;
    volume.drive_type = d.drive_type;
}

#[cfg(target_os = "macos")]
fn refine(root: &crate::core::places_unix::DriveRoot, volume: &mut Volume) {
    let d = crate::core::drive_mac::info(&root.path, root.fstype.as_deref(), &volume.label);
    volume.label = d.label;
    volume.file_system = d.file_system;
    volume.drive_type = d.drive_type;
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn refine(root: &crate::core::places_unix::DriveRoot, volume: &mut Volume) {
    volume.file_system = root.fstype.clone();
}

/// The mount-table row of one drive, by its root.
pub fn drive_root(path: &str) -> Option<crate::core::places_unix::DriveRoot> {
    drive_list().into_iter().find(|r| r.path == path)
}

/// One drive's row, asked for by its root, for the commands that act on a single drive.
pub fn drive_info(path: &str) -> Option<DriveInfo> {
    Some(describe(drive_root(path)?, volume_info))
}

/// One drive's row, asked for by the device behind it: a Linux volume that was renamed is
/// re-mounted under its new name, so its old root is gone.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn drive_info_by_source(source: &str) -> Option<DriveInfo> {
    let root = drive_list()
        .into_iter()
        .find(|r| r.source.as_deref() == Some(source))?;
    Some(describe(root, volume_info))
}

/// The drives to list. Windows' letters are all local here: its own code is unchanged.
#[cfg(windows)]
fn drive_list() -> Vec<crate::core::places_unix::DriveRoot> {
    drive_roots()
        .iter()
        .map(|r| crate::core::places_unix::DriveRoot::local(r))
        .collect()
}

#[cfg(not(windows))]
fn drive_list() -> Vec<crate::core::places_unix::DriveRoot> {
    drive_roots()
}

/// The mounted letters. `GetLogicalDrives` is one bitmask the kernel already has; the
/// `Path::is_dir` probe it replaces opened each letter in turn, which on a disconnected
/// network mapping blocked for the SMB timeout before the window had painted once.
#[cfg(windows)]
fn drive_roots() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::GetLogicalDrives;

    // SAFETY: no arguments, no out-params — the bitmask is the return value.
    let mask = unsafe { GetLogicalDrives() };
    (0u32..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i as u8) as char))
        .collect()
}

/// `/` and the real mounts under the media paths — not the letter grid, which off Windows is a
/// correct empty answer (plan 10, B.2.4).
#[cfg(target_os = "linux")]
fn drive_roots() -> Vec<crate::core::places_unix::DriveRoot> {
    let table = std::fs::read_to_string("/proc/self/mounts")
        .or_else(|_| std::fs::read_to_string("/proc/mounts"))
        .unwrap_or_else(|e| {
            log::error!("drives: cannot read the mount table ({e}); listing only /");
            String::new()
        });
    crate::core::places_unix::linux_drive_roots(&table, &login_name())
}

/// Whose `/media/<user>` to list: `USER`, else `LOGNAME`, else the home folder's name.
#[cfg(target_os = "linux")]
fn login_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|u| !u.is_empty())
        .or_else(|| {
            user_profile().and_then(|h| h.file_name().map(|n| n.to_string_lossy().into_owned()))
        })
        .unwrap_or_default()
}

/// `/` and the volumes in `/Volumes`, from `mount`'s table, minus attached disk images
/// (`hdiutil info`). Either command failing degrades, never empties: no table → just `/`;
/// no image list → a `.dmg` shows as a drive.
#[cfg(target_os = "macos")]
fn drive_roots() -> Vec<crate::core::places_unix::DriveRoot> {
    use crate::core::places_unix::{mac_drive_roots, parse_hdiutil_mount_points, parse_mac_mount};
    let run = |cmd: &str, args: &[&str]| match std::process::Command::new(cmd).args(args).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => {
            log::warn!("drives: {cmd} exited {}", o.status);
            String::new()
        }
        Err(e) => {
            log::warn!("drives: cannot run {cmd} ({e})");
            String::new()
        }
    };
    let mounts = parse_mac_mount(&run("/sbin/mount", &[]));
    let images = parse_hdiutil_mount_points(&run("/usr/bin/hdiutil", &["info"]));
    mac_drive_roots(&mounts, &images)
}

/// Neither Windows, Linux nor macOS: `/` alone, honest rather than empty.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn drive_roots() -> Vec<crate::core::places_unix::DriveRoot> {
    vec![crate::core::places_unix::DriveRoot::local("/")]
}

/// Ask about a volume without Windows putting a modal in front of the user: an empty optical
/// drive or card reader answers `GetVolumeInformationW` with the "There is no disk in the
/// drive" box, which blocks this thread until someone clicks it. `SEM_FAILCRITICALERRORS`
/// turns that into an error return. Restored on the way out so nothing else inherits it.
#[cfg(windows)]
pub(crate) struct QuietDriveErrors(u32);

#[cfg(windows)]
impl QuietDriveErrors {
    pub(crate) fn set() -> Self {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            SetThreadErrorMode, SEM_FAILCRITICALERRORS,
        };
        let mut previous = 0u32;
        // SAFETY: `previous` is a live u32 the call fills in; the flag is a documented one.
        unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut previous) };
        Self(previous)
    }
}

#[cfg(windows)]
impl Drop for QuietDriveErrors {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Diagnostics::Debug::SetThreadErrorMode;
        // SAFETY: puts back exactly what `set` read out of the thread.
        unsafe { SetThreadErrorMode(self.0, std::ptr::null_mut()) };
    }
}

#[cfg(windows)]
fn volume_info(root: &str) -> Volume {
    let p = crate::core::drive_windows::probe(root);
    Volume {
        label: p.label.unwrap_or_else(|| "Local Disk".to_string()),
        total_bytes: p.total_bytes,
        free_bytes: p.free_bytes,
        file_system: p.file_system,
        drive_type: p.drive_type,
    }
}

/// The label (the mount point's last component; `/` gets the platform's name for it) and
/// `(total, free)` from `statvfs`. ⚠️ Free is what an ordinary user can write (`f_bavail`, df's
/// "Avail"), not the root-reserved total. A failed `statvfs` is logged and reads unknown
/// (`None` / `None`), never 0 / 0.
#[cfg(unix)]
fn volume_info(root: &str) -> Volume {
    let label = if root == "/" {
        root_label()
    } else {
        crate::core::places_unix::mount_leaf(root)
    };
    let (total, free) = match statvfs_sizes(root) {
        Ok((total, free)) => (Some(total), Some(free)),
        Err(e) => {
            log::warn!("drives: statvfs({root}) failed: {e}");
            (None, None)
        }
    };
    Volume::plain(label, total, free)
}

#[cfg(unix)]
fn statvfs_sizes(root: &str) -> std::io::Result<(u64, u64)> {
    let c = std::ffi::CString::new(root)?;
    // SAFETY: an all-zero `statvfs` is a valid value of a plain C struct; the call only writes
    // into it, and `c` is a live NUL-terminated string for the whole call.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: as above — both pointers are live for the call.
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // The field widths differ per OS (u32/c_ulong on macOS, u64 on Linux): widen first.
    #[allow(clippy::unnecessary_cast)]
    let (frsize, blocks, avail) = (st.f_frsize as u64, st.f_blocks as u64, st.f_bavail as u64);
    Ok((blocks.saturating_mul(frsize), avail.saturating_mul(frsize)))
}

/// What `/` is called on Linux: "File System".
#[cfg(target_os = "linux")]
fn root_label() -> String {
    crate::core::places_unix::LINUX_ROOT_LABEL.to_string()
}

/// What `/` is called on a Mac: the boot volume's own name, read from the `/Volumes` entry
/// that links back to `/` — ⛔ never the literal `Macintosh HD`.
#[cfg(target_os = "macos")]
fn root_label() -> String {
    use crate::core::places_unix::{mac_boot_volume_name, MAC_ROOT_FALLBACK_LABEL};
    // `read_link` only on what the directory listing itself says is a link (`d_type`, no
    // stat). Every other entry in /Volumes is a mount point, and `readlink` on one steps onto
    // that volume: on an SMB share that is macOS's "access files on a network volume" prompt,
    // which this loop could raise at every launch for anyone with a share mounted.
    let entries: Vec<(String, Option<PathBuf>)> = std::fs::read_dir("/Volumes")
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let is_link = e.file_type().is_ok_and(|t| t.is_symlink());
                    let target = if is_link {
                        std::fs::read_link(e.path()).ok()
                    } else {
                        None
                    };
                    (name, target)
                })
                .collect()
        })
        .unwrap_or_default();
    mac_boot_volume_name(&entries).unwrap_or_else(|| MAC_ROOT_FALLBACK_LABEL.to_string())
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn root_label() -> String {
    "/".to_string()
}

#[cfg(not(any(windows, unix)))]
fn volume_info(_root: &str) -> Volume {
    Volume::plain("Local Disk".into(), None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::drive::DriveType;
    use std::fs;

    #[test]
    fn known_folders_lists_only_what_exists() {
        let dir = std::env::temp_dir().join(format!("velkrys-known-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Desktop")).unwrap();
        fs::create_dir_all(dir.join("Music")).unwrap();

        // no shell answer → USERPROFILE\<name>
        let keys: Vec<_> = known_folders_with(&dir, |_| None)
            .into_iter()
            .map(|f| f.key)
            .collect();
        assert_eq!(keys, ["desktop", "music"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_redirected_known_folder_wins_over_the_profile_path() {
        let dir = std::env::temp_dir().join(format!("velkrys-kfm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Documents")).unwrap();
        let moved = dir.join("OneDrive").join("Documents");
        fs::create_dir_all(&moved).unwrap();

        let redirected = moved.clone();
        let docs = known_folders_with(&dir, move |key| {
            (key == "documents").then(|| redirected.clone())
        })
        .into_iter()
        .find(|f| f.key == "documents")
        .expect("documents is listed");
        assert_eq!(docs.path, moved.to_string_lossy());
        fs::remove_dir_all(dir).unwrap();
    }

    /// A scratch home inside a scratch folder, so a test can also look beside the home.
    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("velkrys-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(&home).unwrap();
        (base, home)
    }

    fn only(key: &'static str, path: PathBuf) -> impl Fn(&'static str) -> Option<PathBuf> {
        move |k| (k == key).then(|| path.clone())
    }

    #[test]
    fn missing_known_folders_are_listed_apart_and_looking_creates_nothing() {
        let (base, home) = scratch("missing");
        fs::create_dir(home.join("Desktop")).unwrap();
        fs::create_dir(home.join("Pictures")).unwrap();
        let musique = home.join("Musique");

        let missing = missing_with(&home, only("music", musique.clone()), &[]);
        let keys: Vec<_> = missing.iter().map(|f| f.key).collect();
        assert_eq!(keys, ["downloads", "documents", "music", "videos"]);
        let music = missing.iter().find(|f| f.key == "music").unwrap();
        assert_eq!(music.path, musique.to_string_lossy());

        let there: Vec<_> = known_folders_with(&home, only("music", musique))
            .iter()
            .map(|f| f.key)
            .collect();
        assert_eq!(there, ["desktop", "pictures"]);
        assert_eq!(fs::read_dir(&home).unwrap().count(), 2);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_folder_switched_off_is_not_missing() {
        let (base, home) = scratch("off");
        let missing = missing_with(&home, |_| None, &["music", "videos"]);
        let keys: Vec<_> = missing.iter().map(|f| f.key).collect();
        assert_eq!(keys, ["desktop", "downloads", "documents", "pictures"]);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_known_folder_is_created_by_key_and_twice_is_fine() {
        let (base, home) = scratch("create");
        let deep = home.join("Médias").join("Musique");
        let made = create_with(&home, "music", only("music", deep.clone())).unwrap();
        assert_eq!(made, deep.to_string_lossy());
        assert!(deep.is_dir());

        fs::write(deep.join("song"), "x").unwrap();
        assert_eq!(
            create_with(&home, "music", only("music", deep.clone())),
            Ok(made)
        );
        assert!(deep.join("song").is_file());

        create_with(&home, "documents", |_| None).unwrap();
        assert!(home.join("Documents").is_dir());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_a_known_key_creates_anything() {
        let (base, home) = scratch("badkey");
        let path = home.join("x").to_string_lossy().into_owned();
        for key in ["", "nope", "Music", "../music", "/tmp/x", path.as_str()] {
            assert!(create_with(&home, key, |_| None).is_err(), "{key}");
        }
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_file_in_the_way_is_an_error_and_stays() {
        let (base, home) = scratch("file");
        fs::write(home.join("Music"), "mine").unwrap();
        assert!(create_with(&home, "music", |_| None).is_err());
        assert_eq!(fs::read_to_string(home.join("Music")).unwrap(), "mine");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn outside_the_home_no_parent_is_ever_created() {
        let (base, home) = scratch("outside");
        let disk = base.join("disk");
        // the disk is not mounted: nothing may appear where it would be
        assert!(create_with(&home, "music", only("music", disk.join("Music"))).is_err());
        assert!(!disk.exists());
        // `..` out of the home, through a folder that exists and through one that does not
        for up in ["..", "new/../.."] {
            let sly = home.join(up).join("disk").join("Music");
            assert!(create_with(&home, "music", only("music", sly)).is_err());
            assert!(!disk.exists() && !home.join("new").exists(), "{up}");
        }
        // mounted: the folder itself is made
        fs::create_dir(&disk).unwrap();
        create_with(&home, "music", only("music", disk.join("Music"))).unwrap();
        assert!(disk.join("Music").is_dir());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_link_out_of_the_home_counts_as_outside() {
        let (base, home) = scratch("link");
        let disk = base.join("disk");
        fs::create_dir(&disk).unwrap();
        std::os::unix::fs::symlink(&disk, home.join("data")).unwrap();
        let through = home.join("data").join("a").join("Music");
        assert!(create_with(&home, "music", only("music", through)).is_err());
        assert_eq!(fs::read_dir(&disk).unwrap().count(), 0);
        // a link to a disk that is gone
        std::os::unix::fs::symlink(base.join("gone"), home.join("Videos")).unwrap();
        assert!(create_with(&home, "videos", |_| None).is_err());
        assert!(!base.join("gone").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn on_linux_the_missing_ones_can_be_created() {
        if std::env::var_os("XDG_CONFIG_HOME").is_some() {
            return; // the real user-dirs.dirs would be read, and it may name real folders
        }
        let (base, home) = scratch("linux");
        fs::create_dir(home.join(".config")).unwrap();
        let names = "XDG_MUSIC_DIR=\"$HOME/Musique\"\n";
        fs::write(home.join(".config/user-dirs.dirs"), names).unwrap();
        assert_eq!(missing_known_folders(&home).len(), 6);
        let made = create_known_folder(&home, "music").unwrap();
        assert_eq!(made, home.join("Musique").to_string_lossy());
        assert_eq!(missing_known_folders(&home).len(), 5);
        assert_eq!(known_folders(&home)[0].path, made);
        // switched off by the person: not missing, and a folder of that name still shows
        let names = "XDG_MUSIC_DIR=\"$HOME/Musique\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n";
        fs::write(home.join(".config/user-dirs.dirs"), names).unwrap();
        let missing = missing_known_folders(&home);
        assert!(missing.iter().all(|f| f.key != "videos"), "{missing:?}");
        assert_eq!(missing.len(), 4);
        fs::create_dir(home.join("Videos")).unwrap();
        assert!(known_folders(&home).iter().any(|f| f.key == "videos"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn off_linux_nothing_is_missing_and_nothing_is_created() {
        let (base, home) = scratch("offlinux");
        assert!(missing_known_folders(&home).is_empty());
        assert!(create_known_folder(&home, "music").is_err());
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_init_script_carries_this_platforms_label() {
        let script = platform_init_script();
        assert!(script.starts_with("window.__VELKRYS_PLATFORM__ = Object.freeze({"));
        assert!(script.contains(&format!("\"thisPcLabel\":\"{THIS_PC_LABEL}\"")));
        assert!(script.contains(&format!("\"os\":\"{}\"", std::env::consts::OS)));
        assert!(script.contains(&format!(
            "\"channel\":\"{}\"",
            crate::core::channel::CURRENT.as_str()
        )));
        assert!(script.contains(&format!("\"updater\":{}", crate::core::channel::UPDATER)));
        #[cfg(windows)]
        assert_eq!(THIS_PC_LABEL, "This PC");
        #[cfg(target_os = "macos")]
        assert_eq!(THIS_PC_LABEL, "This Mac");
        #[cfg(target_os = "linux")]
        assert_eq!(THIS_PC_LABEL, "This Computer");
    }

    #[test]
    #[cfg(windows)]
    fn the_shell_knows_the_desktop() {
        let p = shell_known_folder("desktop").expect("the shell answers for Desktop");
        assert!(p.is_dir(), "{}", p.display());
        assert!(shell_known_folder("nope").is_none());
    }

    #[test]
    #[cfg(windows)]
    fn the_system_drive_is_listed_with_a_size() {
        let c = drives()
            .into_iter()
            .find(|d| d.path == "C:\\")
            .expect("C:\\ exists");
        let (total, free) = (c.total_bytes.expect("total"), c.free_bytes.expect("free"));
        assert!(total > 0);
        assert!(free <= total);
        assert!(!c.label.is_empty());
    }

    #[test]
    fn a_network_drive_is_never_asked_for_its_sizes() {
        let share = DriveRoot {
            path: "/Volumes/media".into(),
            network: true,
            source: Some("//host/media".into()),
            fstype: Some("smbfs".into()),
        };
        let d = describe(share, |root| panic!("volume_info was called for {root}"));
        assert_eq!(d.label, "media");
        assert_eq!((d.total_bytes, d.free_bytes), (None, None));
        assert!(d.network);
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["network"], serde_json::Value::Bool(true), "{v}");
    }

    /// A probe whose `N:\` is a dead share: it answers, but only after 3 s.
    fn slow_n(root: &str) -> Volume {
        if root == "N:\\" {
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        Volume::plain("Disk".into(), Some(10), Some(4))
    }

    fn local_disk(_root: &str) -> Known {
        Known {
            drive_type: DriveType::Fixed,
            mapped: None,
        }
    }

    #[test]
    fn a_mapped_drive_that_does_not_answer_keeps_its_name_and_its_rename() {
        fn films(root: &str) -> Known {
            if root != "N:\\" {
                return local_disk(root);
            }
            Known {
                drive_type: DriveType::Network,
                mapped: Some(Mapped {
                    share: r"\\server\media".into(),
                    name: Some("Films".into()),
                }),
            }
        }
        let roots = ["C:\\", "N:\\"].map(DriveRoot::local).to_vec();
        let d = list_drives(roots, slow_n, films, std::time::Duration::from_millis(200));
        assert_eq!(d[0].label, "Disk");
        assert_eq!(d[1].label, "Films");
        assert_eq!(d[1].drive_type, DriveType::Network);
        assert_eq!(d[1].can_rename, cfg!(windows));
        assert_eq!((d[1].total_bytes, d[1].free_bytes), (None, None));
    }

    #[test]
    fn a_slow_drive_does_not_hold_up_the_others() {
        let roots = ["C:\\", "N:\\", "D:\\"].map(DriveRoot::local).to_vec();
        let started = std::time::Instant::now();
        let d = list_drives(
            roots,
            slow_n,
            local_disk,
            std::time::Duration::from_millis(200),
        );
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(1), "waited {took:?}");
        let paths: Vec<_> = d.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["C:\\", "N:\\", "D:\\"]);
        assert_eq!((d[0].total_bytes, d[2].free_bytes), (Some(10), Some(4)));
        assert_eq!((d[1].total_bytes, d[1].free_bytes), (None, None));
        assert_eq!(d[1].label, unanswered_label("N:\\", DriveType::Fixed));
        assert!(!d[1].network);
    }

    /// A hard disk that is asleep answers after the wait: it is still a disk with a name.
    #[test]
    fn a_local_drive_that_is_only_slow_keeps_its_rename() {
        let wait = std::time::Duration::from_millis(200);
        let d = list_drives(vec![DriveRoot::local("N:\\")], slow_n, local_disk, wait);
        assert_eq!(d[0].total_bytes, None, "it was the slow row that came back");
        assert!(d[0].can_rename);
        assert_eq!(d[0].drive_type, DriveType::Fixed);
        #[cfg(windows)]
        assert_eq!(d[0].label, "Local Disk");
    }

    #[test]
    fn an_unanswered_drive_offers_rename_only_when_something_is_known_of_it() {
        let row = |known| unanswered_row(DriveRoot::local("N:\\"), known);
        let of = |drive_type| {
            Some(Known {
                drive_type,
                mapped: None,
            })
        };
        for t in [DriveType::Fixed, DriveType::Removable, DriveType::Ram] {
            assert!(row(of(t)).can_rename, "{t:?}");
        }
        // a remote letter with no share behind it, a disc, and a drive nothing is known of
        for k in [of(DriveType::Network), of(DriveType::Optical), None] {
            assert!(!row(k.clone()).can_rename, "{k:?}");
        }
    }

    #[test]
    fn fast_drives_come_back_without_waiting_out_the_limit() {
        let roots = ["C:\\", "D:\\"].map(DriveRoot::local).to_vec();
        let started = std::time::Instant::now();
        let d = list_drives(
            roots,
            slow_n,
            local_disk,
            std::time::Duration::from_secs(10),
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(d.len() == 2 && d.iter().all(|d| d.total_bytes == Some(10)));
    }

    #[test]
    fn a_drive_whose_probe_panics_is_dropped_and_the_rest_come_back_at_once() {
        fn panics_on_e(root: &str) -> Volume {
            assert_ne!(root, "E:\\", "a probe that panics");
            Volume::plain("Disk".into(), None, None)
        }
        let roots = ["C:\\", "E:\\"].map(DriveRoot::local).to_vec();
        let started = std::time::Instant::now();
        let d = list_drives(
            roots,
            panics_on_e,
            local_disk,
            std::time::Duration::from_secs(10),
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        let paths: Vec<_> = d.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["C:\\"]);
    }

    #[test]
    fn a_local_drive_is_asked_once() {
        let mut asked = Vec::new();
        let d = describe(DriveRoot::local("/Volumes/Stick"), |root| {
            asked.push(root.to_string());
            Volume::plain("Stick".into(), Some(10), Some(4))
        });
        assert_eq!(asked, ["/Volumes/Stick"]);
        assert_eq!(
            (d.total_bytes, d.free_bytes, d.network),
            (Some(10), Some(4), false)
        );
    }

    #[test]
    fn an_unknown_size_serialises_as_null_not_zero() {
        let d = DriveInfo {
            path: "/".into(),
            label: "File System".into(),
            total_bytes: None,
            free_bytes: None,
            network: false,
            drive_type: DriveType::Fixed,
            file_system: None,
            can_rename: true,
            ejectable: false,
        };
        let v = serde_json::to_value(&d).unwrap();
        assert!(v["totalBytes"].is_null() && v["freeBytes"].is_null(), "{v}");
        let known = DriveInfo {
            total_bytes: Some(10),
            free_bytes: Some(4),
            ..d
        };
        let v = serde_json::to_value(&known).unwrap();
        assert_eq!(v["totalBytes"].as_u64(), Some(10));
        assert_eq!(v["freeBytes"].as_u64(), Some(4));
    }

    #[test]
    #[cfg(unix)]
    fn a_failed_statvfs_reads_unknown() {
        let v = volume_info("/definitely/not/a/mount");
        assert_eq!((v.total_bytes, v.free_bytes), (None, None));
    }
}
