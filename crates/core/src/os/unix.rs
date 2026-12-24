//! macOS and Linux: drives, Trash, file manager. Uses the standard library, `libc` and the `trash`
//! crate only, no private Apple API.

use super::{Drive, Replace};
use crate::i18n::{t, tf};
use crate::tr;
use std::ffi::CString;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// (total, free) bytes of the volume that holds `path`.
pub fn space(path: &str) -> (u64, u64) {
    let Ok(c) = CString::new(path) else { return (0, 0) };
    // SAFETY: the OS fills `st` completely when the call returns 0.
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut st) != 0 {
            return (0, 0);
        }
        let unit = st.f_frsize as u64;
        (st.f_blocks as u64 * unit, st.f_bavail as u64 * unit)
    }
}

pub fn drives() -> Vec<Drive> {
    let mut boot = String::from(if cfg!(target_os = "macos") { "Macintosh HD" } else { t(tr!("Computer")) });
    let mut others: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if ft.is_symlink() {
                // The boot volume shows up in /Volumes as a symlink back to "/".
                if std::fs::canonicalize(e.path()).map(|p| p == Path::new("/")).unwrap_or(false) {
                    boot = name;
                }
            } else if ft.is_dir() && !is_system_volume(&name) {
                others.push((format!("/Volumes/{name}"), name));
            }
        }
    }
    let mut out = Vec::new();
    let (total, free) = space("/");
    out.push(Drive { root: "/".into(), name: boot, label: String::new(), fs: String::new(), total, free });
    others.sort();
    for (root, name) in others {
        let (total, free) = space(&root);
        if total > 0 {
            out.push(Drive { root, name, label: String::new(), fs: String::new(), total, free });
        }
    }
    out
}

/// Helper volumes of the system (recovery, preboot, swap…): no user data lives there, and they
/// report the size of their whole container, so they would look like a full drive.
fn is_system_volume(name: &str) -> bool {
    if matches!(name, "Recovery" | "Preboot" | "VM" | "Update" | "xarts" | "iSCPreboot" | "Hardware" | "Data") {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(c) = CString::new(format!("/Volumes/{name}")) else { return true };
        // SAFETY: the OS fills `st` completely when the call returns 0.
        unsafe {
            let mut st: libc::statfs = std::mem::zeroed();
            if libc::statfs(c.as_ptr(), &mut st) == 0 && st.f_flags & (libc::MNT_DONTBROWSE as u32) != 0 {
                return true;
            }
        }
    }
    false
}

pub fn is_admin() -> bool {
    // SAFETY: the call takes no arguments and never fails.
    unsafe { libc::geteuid() == 0 }
}

/// macOS has no UAC-like way to reopen an app as administrator; read access is granted by the user
/// in System Settings (Full Disk Access).
pub const CAN_ELEVATE: bool = false;

pub fn relaunch_admin() -> bool {
    false
}

pub fn raise_privileges() {}

pub fn init_thread() {}

pub fn reveal(path: &str) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    } else {
        let dir = Path::new(path).parent().unwrap_or(Path::new("/"));
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

/// Opens a web address in the default browser.
pub fn open_url(url: &str) {
    let tool = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(tool).arg(url).spawn();
}

/// How the copy of the app that runs from `exe` can be replaced: macOS swaps the whole `.app` bundle.
pub fn replaceable(exe: &Path) -> Replace {
    let Some(bundle) = exe.ancestors().find(|d| d.extension().is_some_and(|e| e == "app")) else {
        return Replace::No;
    };
    // An app that was never moved out of its download runs from a read-only copy in a hidden place.
    if bundle.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Replace::No;
    }
    if writable(bundle) && bundle.parent().is_some_and(writable) {
        Replace::Quietly
    } else if bundle.starts_with("/Volumes") {
        Replace::No // still on its disk image
    } else {
        Replace::Asking
    }
}

fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: `c` is a NUL-terminated string that outlives the call, which only reads it.
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// Only Windows needs to know: swapping the bundle on macOS is one step that cannot be cut in half.
pub fn shutting_down() -> bool {
    false
}

/// Root of a volume: `/` or `/Volumes/<name>`.
pub fn is_volume_root(path: &str) -> bool {
    path == "/" || path.strip_prefix("/Volumes/").is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
}

/// Root of the volume that holds `path`.
pub fn volume_of(path: &str) -> String {
    match path.strip_prefix("/Volumes/").and_then(|rest| rest.split('/').next()) {
        Some(name) if !name.is_empty() => format!("/Volumes/{name}"),
        _ => "/".into(),
    }
}

/// The current user's Trash folder on volume `root`.
fn trash_dir(root: &str) -> PathBuf {
    if root == "/" {
        PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".Trash")
    } else {
        // SAFETY: the call takes no arguments and never fails.
        let uid = unsafe { libc::getuid() };
        Path::new(root).join(".Trashes").join(uid.to_string())
    }
}

fn measure(path: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(path) else { return 0 };
    if !m.is_dir() {
        return m.blocks() * 512;
    }
    let Ok(rd) = std::fs::read_dir(path) else { return 0 };
    rd.flatten().map(|e| measure(&e.path())).sum()
}

/// (bytes, number of items) in the Trash of volume `root`.
pub fn recycle_info(root: &str) -> (u64, u64) {
    let Ok(rd) = std::fs::read_dir(trash_dir(root)) else { return (0, 0) };
    let (mut bytes, mut items) = (0u64, 0u64);
    for e in rd.flatten() {
        if e.file_name() == ".DS_Store" {
            continue;
        }
        bytes += measure(&e.path());
        items += 1;
    }
    (bytes, items)
}

pub fn empty_recycle(root: &str) {
    let Ok(rd) = std::fs::read_dir(trash_dir(root)) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let _ = if is_dir { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
}

/// Moves a file or directory to the Trash.
pub fn trash(path: &str, _owner: isize) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let res = {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        // Talk to the file system directly instead of scripting Finder: needs no automation permission.
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path)
    };
    #[cfg(not(target_os = "macos"))]
    let res = trash::delete(path);
    res.map_err(|e| tf(tr!("Could not move to the Trash: {error}"), &[("error", &e)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_a_bundle_in_its_own_place_can_be_replaced() {
        let dir = std::env::temp_dir().join(format!("piaz-sweep-copy-{}", std::process::id()));
        let made = |at: &str| {
            let bin = dir.join(at).join("Contents/MacOS");
            std::fs::create_dir_all(&bin).unwrap();
            replaceable(&bin.join("app"))
        };
        assert_eq!(made("bare"), Replace::No);
        assert_eq!(made("A.app"), Replace::Quietly);
        assert_eq!(made("AppTranslocation/X/d/A.app"), Replace::No);
        assert_eq!(replaceable(Path::new("/Volumes/No such image/A.app/Contents/MacOS/app")), Replace::No);
        // SAFETY: the call takes no arguments and never fails.
        if unsafe { libc::geteuid() } != 0 {
            std::fs::set_permissions(dir.join("A.app"), PermissionsExt::from_mode(0o555)).unwrap();
            assert_eq!(replaceable(&dir.join("A.app/Contents/MacOS/app")), Replace::Asking);
            std::fs::set_permissions(dir.join("A.app"), PermissionsExt::from_mode(0o755)).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
