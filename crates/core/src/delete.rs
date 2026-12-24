//! Permanent deletion, in parallel. Never follows a junction or a symlink.

use crate::i18n::t;
use crate::tr;
use rayon::prelude::*;
use std::fs;
use std::io;
use std::path::{Path, PathBuf, MAIN_SEPARATOR as SEP};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

#[derive(Default)]
pub struct DelCtl {
    pub cancel: AtomicBool,
    pub bytes: AtomicU64,
    pub files: AtomicU64,
    pub done: AtomicU64,
    pub current: Mutex<String>,
}

type FirstErr = Mutex<Option<String>>;

fn gone(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

/// Links to directories (junctions and directory symlinks on Windows) are removed with the
/// "remove directory" call. On macOS and Linux every link is removed like a file.
#[cfg(windows)]
fn is_link_dir(ft: &fs::FileType) -> bool {
    use std::os::windows::fs::FileTypeExt;
    ft.is_symlink_dir()
}
#[cfg(not(windows))]
fn is_link_dir(_: &fs::FileType) -> bool {
    false
}

fn os_msg(e: &io::Error) -> String {
    #[cfg(windows)]
    match e.raw_os_error() {
        Some(32) | Some(33) => return t(tr!("in use by another program")).into(),
        Some(145) => return t(tr!("some of its contents could not be deleted")).into(),
        Some(206) => return t(tr!("the path is too long")).into(),
        Some(1920) => return t(tr!("Windows does not allow access to this file")).into(),
        _ => {}
    }
    match e.kind() {
        io::ErrorKind::PermissionDenied => t(tr!("access denied (the file is open, or you lack permission)")).into(),
        io::ErrorKind::DirectoryNotEmpty => t(tr!("some of its contents could not be deleted")).into(),
        _ => e.to_string(),
    }
}

fn note(first: &FirstErr, path: &Path, e: &io::Error) {
    let mut slot = first.lock().unwrap();
    if slot.is_none() {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        *slot = Some(format!("{name}: {}", os_msg(e)));
    }
}

fn clear_readonly(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(path, perm);
        }
    }
}

/// Runs `op`; if access is denied, clears the read-only attribute and tries once more.
fn retry(path: &Path, op: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    match op(path) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            clear_readonly(path);
            op(path)
        }
        other => other,
    }
}

fn finish(res: io::Result<()>, path: &Path, first: &FirstErr) -> bool {
    match res {
        Ok(()) => true,
        Err(e) if gone(&e) => true,
        Err(e) => {
            note(first, path, &e);
            false
        }
    }
}

fn rm_file(path: &Path, len: u64, ctl: &DelCtl, first: &FirstErr) -> bool {
    let ok = finish(retry(path, |p| fs::remove_file(p)), path, first);
    if ok {
        ctl.bytes.fetch_add(len, Relaxed);
        ctl.files.fetch_add(1, Relaxed);
    }
    ok
}

fn rm_dir(path: &Path, ctl: &DelCtl, first: &FirstErr) -> bool {
    if ctl.cancel.load(Relaxed) {
        return false;
    }
    let entries: Vec<fs::DirEntry> = match fs::read_dir(path) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(e) if gone(&e) => return true,
        Err(e) => {
            note(first, path, &e);
            return false;
        }
    };
    let ok = entries
        .par_iter()
        .map(|e| {
            let p = e.path();
            match e.file_type() {
                Ok(ft) if ft.is_dir() => rm_dir(&p, ctl, first),
                // Junction or directory symlink: remove the link only, never touch its target.
                Ok(ft) if is_link_dir(&ft) => finish(retry(&p, |q| fs::remove_dir(q)), &p, first),
                Ok(_) => rm_file(&p, e.metadata().map(|m| m.len()).unwrap_or(0), ctl, first),
                Err(err) => {
                    note(first, &p, &err);
                    false
                }
            }
        })
        .reduce(|| true, |a, b| a && b);
    ok && finish(retry(path, |p| fs::remove_dir(p)), path, first)
}

/// The path in a form the OS takes literally. On Windows a plain path loses trailing dots and spaces
/// and is limited to 260 characters; with the `\\?\` prefix neither applies.
#[cfg(windows)]
fn exact(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s.as_bytes().get(1) == Some(&b':') {
        PathBuf::from(format!(r"\\?\{s}"))
    } else {
        path.to_path_buf()
    }
}
#[cfg(not(windows))]
fn exact(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Drops every item that lies inside another item of the list, so nothing is deleted twice.
pub fn outermost<T>(mut items: Vec<T>, path: impl Fn(&T) -> &str) -> Vec<T> {
    items.sort_by_key(|i| path(i).len());
    let mut roots: Vec<String> = Vec::new();
    items.retain(|i| {
        let p = path(i).trim_end_matches(SEP).to_lowercase();
        let inside = roots
            .iter()
            .any(|r| p.strip_prefix(r.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(SEP)));
        if !inside {
            roots.push(p);
        }
        !inside
    });
    items
}

/// Deletes a file or a whole directory for good. Returns the first error met on the way.
pub fn remove(path: &Path, ctl: &DelCtl) -> Result<(), String> {
    let path = &exact(path);
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if gone(&e) => return Ok(()),
        Err(e) => return Err(os_msg(&e)),
    };
    let ft = meta.file_type();
    let first: FirstErr = Mutex::new(None);
    let ok = if ft.is_dir() {
        rm_dir(path, ctl, &first)
    } else if is_link_dir(&ft) {
        finish(retry(path, |p| fs::remove_dir(p)), path, &first)
    } else {
        rm_file(path, meta.len(), ctl, &first)
    };
    if ok {
        return Ok(());
    }
    Err(first.into_inner().unwrap().unwrap_or_else(|| {
        if ctl.cancel.load(Relaxed) {
            t(tr!("Stopped half way")).into()
        } else {
            t(tr!("Could not be deleted")).into()
        }
    }))
}

/// Measures what is left of a partly deleted directory: (bytes, number of files).
pub fn measure(path: &Path) -> (u64, u64) {
    measure_in(&exact(path))
}

fn measure_in(path: &Path) -> (u64, u64) {
    let Ok(rd) = fs::read_dir(path) else { return (0, 0) };
    let (mut bytes, mut files) = (0u64, 0u64);
    for e in rd.filter_map(|e| e.ok()) {
        match e.file_type() {
            Ok(ft) if ft.is_dir() => {
                let (b, f) = measure_in(&e.path());
                bytes += b;
                files += f;
            }
            Ok(ft) if ft.is_symlink() => {}
            _ => {
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                files += 1;
            }
        }
    }
    (bytes, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outermost_keeps_only_the_top_items() {
        let p = |s: &str| s.replace('/', std::path::MAIN_SEPARATOR_STR);
        let list = ["/data/a/b", "/data/A", "/data/ab", "/data/a/", "/other/x"].map(p).to_vec();
        let kept = outermost(list, |s| s);
        assert_eq!(kept, ["/data/A", "/data/ab", "/other/x"].map(p));
    }

    #[test]
    fn a_missing_path_counts_as_deleted() {
        let gone = std::env::temp_dir().join("piaz-sweep-test-does-not-exist");
        assert_eq!(remove(&gone, &DelCtl::default()), Ok(()));
    }

    #[test]
    fn stopping_leaves_the_folder_in_place() {
        let dir = std::env::temp_dir().join(format!("piaz-sweep-test-stop-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("file"), "x").unwrap();
        let ctl = DelCtl::default();
        ctl.cancel.store(true, Relaxed);
        assert!(remove(&dir, &ctl).is_err());
        assert!(dir.join("file").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }
}
