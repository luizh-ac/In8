//! Desktop shortcuts that installers drop on Windows. With "Don't keep desktop shortcuts" on, the
//! runner looks at the desktops before an install and deletes the shortcuts that appeared during it,
//! leaving the ones that were already there alone.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// The shortcuts on each desktop at one moment.
pub struct Snapshot(Vec<(PathBuf, HashSet<OsString>)>);

impl Snapshot {
    /// The user's desktop and the shared one (installers for every user put shortcuts there).
    pub fn of_desktops() -> Self {
        Self::of(desktops())
    }

    fn of(dirs: Vec<PathBuf>) -> Self {
        Self(
            dirs.into_iter()
                .map(|dir| {
                    let found = shortcuts_in(&dir);
                    (dir, found)
                })
                .collect(),
        )
    }

    /// Deletes the shortcuts that weren't there when the snapshot was taken.
    pub fn remove_new(&self, log: &mut impl FnMut(String)) {
        for (dir, before) in &self.0 {
            for name in shortcuts_in(dir).difference(before) {
                let path = dir.join(name);
                match fs::remove_file(&path) {
                    Ok(()) => log(format!("Removed desktop shortcut {}", path.display())),
                    Err(error) => log(format!(
                        "Couldn't remove desktop shortcut {}: {error}",
                        path.display()
                    )),
                }
            }
        }
    }
}

/// File names of the shortcuts (`.lnk`, `.url`) in a folder; empty if it can't be read.
fn shortcuts_in(dir: &Path) -> HashSet<OsString> {
    let Ok(entries) = fs::read_dir(dir) else {
        return HashSet::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.file_name())
        .filter(|name| {
            Path::new(name)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url")
                })
        })
        .collect()
}

#[cfg(windows)]
fn desktops() -> Vec<PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};
    [&FOLDERID_Desktop, &FOLDERID_PublicDesktop]
        .into_iter()
        .filter_map(known_folder)
        .collect()
}

/// Where Windows keeps a known folder (the desktop may be moved, e.g. into OneDrive).
#[cfg(windows)]
fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    let mut path: *mut u16 = std::ptr::null_mut();
    // SAFETY: `id` is a valid GUID and `path` receives a string Windows allocates; it's freed below
    // whatever the result.
    let result = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut path) };
    let found = (result == 0 && !path.is_null()).then(|| {
        // SAFETY: on success `path` is a NUL-terminated wide string.
        let len = (0..).take_while(|&i| unsafe { *path.add(i) } != 0).count();
        // SAFETY: the `len` characters before the NUL are part of the string.
        let wide = unsafe { std::slice::from_raw_parts(path, len) };
        PathBuf::from(OsString::from_wide(wide))
    });
    // SAFETY: `path` came from SHGetKnownFolderPath (null is allowed).
    unsafe { CoTaskMemFree(path as *const _) };
    found
}

#[cfg(not(windows))]
fn desktops() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_shortcuts_that_appeared() {
        let dir = std::env::temp_dir().join(format!("in8-shortcuts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Old.lnk"), "").unwrap();
        let snapshot = Snapshot::of(vec![dir.clone(), dir.join("missing")]);

        for name in ["New.lnk", "Site.URL", "notes.txt"] {
            fs::write(dir.join(name), "").unwrap();
        }
        let mut lines = Vec::new();
        snapshot.remove_new(&mut |line| lines.push(line));

        let mut left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["Old.lnk", "notes.txt"]);
        assert_eq!(lines.len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
