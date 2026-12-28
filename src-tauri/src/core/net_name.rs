//! The name of a mapped network drive on THIS PC (Windows). A share has no label of its own that
//! a guest may change (`SetVolumeLabelW` fails with 87), so Explorer keeps the name a person types
//! per user, in the registry:
//!
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\MountPoints2\##server#share`,
//! value `_LabelFromReg`.
//!
//! Velkrys reads and writes the same value, so both programs show one name. Nothing on the server
//! changes, and nobody else sees it.
//!
//! ⛔ Nothing here asks the server: a letter's share path comes from the records Windows keeps on
//! this machine, so a server that is off holds nothing up.

// off Windows only the pure rules are used, by the tests
#![cfg_attr(not(windows), allow(dead_code))]

/// A letter mapped to a share, as far as this PC knows it without asking the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    /// `\\server\share`
    pub share: String,
    /// The name given on this PC, if any.
    pub name: Option<String>,
}

impl Mapped {
    /// What to call it when the volume itself has not answered: its name here, else the share's.
    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| share_leaf(&self.share))
    }
}

/// `\\server\share` → `share`.
fn share_leaf(share: &str) -> String {
    let leaf = share.trim_end_matches('\\').rsplit('\\').next();
    leaf.unwrap_or(share).to_string()
}

/// Explorer's key name for a share: every backslash becomes `#`.
fn key_name(share: &str) -> String {
    share.trim_end_matches('\\').replace('\\', "#")
}

/// Velkrys' own limit, the length of an NTFS label. Explorer's limit for a share is not documented;
/// a longer name that is already there is still shown whole.
const MAX_NAME: usize = 32;

/// A name for a network drive, trimmed, or the one plain sentence that says why not. ⚠️ Empty is
/// allowed here and nowhere else: it takes the name away, and the share's own comes back.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if let Some(c) = name.chars().find(|c| c.is_control()) {
        return Err(format!("A drive name can't contain {c:?}."));
    }
    if name.encode_utf16().count() > MAX_NAME {
        return Err(format!(
            "A network drive name can be at most {MAX_NAME} characters."
        ));
    }
    Ok(name.to_string())
}

/// What this PC knows of the letter at `root` (`Z:\`); `None` when it is not a mapped share.
#[cfg(windows)]
pub fn mapped(root: &str) -> Option<Mapped> {
    let share = imp::share_of(root)?;
    let name = imp::read(imp::MOUNT_POINTS, &share);
    Some(Mapped { share, name })
}

#[cfg(not(windows))]
pub fn mapped(_root: &str) -> Option<Mapped> {
    None
}

#[cfg(windows)]
pub use imp::rename;

#[cfg(windows)]
mod imp {
    use super::key_name;
    use crate::core::registry;

    pub(super) const MOUNT_POINTS: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\MountPoints2";
    const VALUE: &str = "_LabelFromReg";

    /// Names the mapped drive at `root` on this PC and tells Explorer. `name` has been through
    /// `check_name`; an empty one takes the name away.
    pub fn rename(root: &str, share: &str, name: &str) -> std::io::Result<()> {
        write(MOUNT_POINTS, share, name)?;
        tell_explorer(root);
        Ok(())
    }

    /// The name kept for `share` under `base` (a parameter so a test never opens the real key).
    pub(super) fn read(base: &str, share: &str) -> Option<String> {
        registry::read_sz(&format!("{base}\\{}", key_name(share)), VALUE)
            .unwrap_or_else(|e| {
                log::warn!("net_name: the drive's name could not be read: {e}");
                None
            })
            .filter(|s| !s.trim().is_empty())
    }

    pub(super) fn write(base: &str, share: &str, name: &str) -> std::io::Result<()> {
        let key = format!("{base}\\{}", key_name(share));
        if name.is_empty() {
            registry::delete_value(&key, VALUE)
        } else {
            registry::write_sz(&key, VALUE, name)
        }
    }

    /// The share behind a drive root. Only exactly `X:\` counts, and only a letter Windows calls
    /// remote is looked up.
    pub(super) fn share_of(root: &str) -> Option<String> {
        use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, NO_ERROR};
        use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_REMOTE: u32 = 4;

        let b = root.as_bytes();
        if b.len() != 3 || !b[0].is_ascii_alphabetic() || &b[1..] != b":\\" {
            return None;
        }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // SAFETY: a NUL-terminated string that outlives the call.
        if unsafe { GetDriveTypeW(wide(root).as_ptr()) } != DRIVE_REMOTE {
            return None;
        }
        let letter = wide(&root[..2]);
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: `letter` is NUL-terminated; `buf` holds `len` units and both outlive the call.
        let mut rc = unsafe { WNetGetConnectionW(letter.as_ptr(), buf.as_mut_ptr(), &mut len) };
        if rc == ERROR_MORE_DATA {
            buf = vec![0u16; len as usize];
            // SAFETY: as above, with the size Windows asked for.
            rc = unsafe { WNetGetConnectionW(letter.as_ptr(), buf.as_mut_ptr(), &mut len) };
        }
        let found = if rc == NO_ERROR {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            // a remembered mapping that is not connected right now: its record is still here
            registry::read_sz(&format!("Network\\{}", &root[..1]), "RemotePath")
                .ok()
                .flatten()
        };
        found.filter(|s| s.starts_with("\\\\"))
    }

    /// Asks open Explorer windows to read the drive's name again. On its own thread: the shell
    /// looks the drive up to say so, and that must not wait on a server that is off.
    fn tell_explorer(root: &str) {
        use windows_sys::Win32::UI::Shell::{
            SHChangeNotify, SHCNE_RENAMEFOLDER, SHCNE_UPDATEITEM, SHCNF_PATHW,
        };
        let path: Vec<u16> = root.encode_utf16().chain([0]).collect();
        std::thread::spawn(move || {
            let p = path.as_ptr().cast();
            // SAFETY: SHCNF_PATHW takes NUL-terminated UTF-16 paths; `path` lives in this thread
            // past both calls, and UPDATEITEM's second item is null as documented.
            unsafe {
                SHChangeNotify(SHCNE_RENAMEFOLDER as i32, SHCNF_PATHW, p, p);
                SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW, p, std::ptr::null());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_explorers_spelling_of_the_share() {
        assert_eq!(key_name(r"\\Server\media"), "##Server#media");
        assert_eq!(key_name(r"\\10.0.0.5\a b\deep\"), "##10.0.0.5#a b#deep");
    }

    #[test]
    fn a_drive_that_has_not_answered_is_called_by_its_name_here_else_the_shares() {
        let mut m = Mapped {
            share: r"\\server\media".into(),
            name: Some("Films".into()),
        };
        assert_eq!(m.label(), "Films");
        m.name = None;
        assert_eq!(m.label(), "media");
    }

    #[test]
    fn the_rules_for_a_name() {
        assert_eq!(check_name("  My NAS  "), Ok("My NAS".into()));
        assert_eq!(check_name("   "), Ok(String::new()));
        assert!(check_name(&"a".repeat(32)).is_ok());
        assert_eq!(
            check_name(&"a".repeat(33)),
            Err("A network drive name can be at most 32 characters.".into())
        );
        assert!(check_name("a\nb").unwrap_err().contains("can't contain"));
    }

    /// ⛔ Under a scratch key of its own, never the person's real MountPoints2.
    #[test]
    #[cfg(windows)]
    fn a_name_is_written_read_and_taken_away() {
        use crate::core::registry;
        struct Scratch(String);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = registry::delete_tree(&self.0);
                let _ = registry::delete_key_if_empty("Software\\VelkrysTest");
            }
        }
        let base = Scratch(format!(
            "Software\\VelkrysTest\\net_name_{}",
            std::process::id()
        ));
        let share = r"\\server\media";
        assert_eq!(imp::read(&base.0, share), None);
        // taking away a name that was never given is fine
        imp::write(&base.0, share, "").unwrap();
        imp::write(&base.0, share, "Films été").unwrap();
        assert_eq!(imp::read(&base.0, share), Some("Films été".into()));
        let raw = registry::read_sz(&format!("{}\\##server#media", base.0), "_LabelFromReg");
        assert_eq!(raw.unwrap(), Some("Films été".into()));
        assert_eq!(imp::read(&base.0, r"\\server\other"), None);
        imp::write(&base.0, share, "").unwrap();
        assert_eq!(imp::read(&base.0, share), None);
    }

    #[test]
    #[cfg(windows)]
    fn a_local_drive_and_a_path_inside_one_are_not_mapped() {
        for p in ["C:\\", "C:\\Windows", "C:", r"\\server\media", "", "é:\\"] {
            assert_eq!(mapped(p), None, "{p}");
        }
    }

    /// Read only: the names this PC has for its mapped drives, next to what the listing shows.
    #[test]
    #[cfg(windows)]
    #[ignore = "reads the real mapped drives; prints what it sees"]
    fn live_mapped_names() {
        for d in crate::core::shell::drives() {
            let m = mapped(&d.path);
            println!(
                "{} label {:?} rename {} {m:?}",
                d.path, d.label, d.can_rename
            );
            if let Some(name) = m.and_then(|m| m.name) {
                assert_eq!(d.label, name);
                assert!(d.can_rename);
                let details = crate::core::drive_windows::volume_details(&d.path);
                assert_eq!(details.label, name);
            }
        }
    }
}
