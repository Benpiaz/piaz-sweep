//! Windows: drives, administrator rights, Recycle Bin, Explorer.

use super::{Drive, Replace};
use crate::ffi::*;
use crate::i18n::{t, tf};
use crate::tr;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::ptr::{null, null_mut};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// (total, free) bytes of the volume that holds `path`.
pub fn space(path: &str) -> (u64, u64) {
    let w = wide(path);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    (total, avail)
}

pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i) as char);
        let w = wide(&root);
        let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
        if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
            continue;
        }
        let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
        let ok = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                label.as_mut_ptr(),
                261,
                null_mut(),
                null_mut(),
                null_mut(),
                fs.as_mut_ptr(),
                261,
            )
        };
        if ok == 0 {
            continue;
        }
        let (total, free) = space(&root);
        if total == 0 {
            continue;
        }
        let name = root[..2].to_string();
        out.push(Drive { root, name, label: from_wide(&label), fs: from_wide(&fs), total, free });
    }
    out
}

pub fn is_admin() -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let (mut elevated, mut ret) = (0u32, 0u32);
        let ok = GetTokenInformation(token, TOKEN_ELEVATION_CLASS, &mut elevated as *mut u32 as *mut _, 4, &mut ret);
        CloseHandle(token);
        ok != 0 && elevated != 0
    }
}

/// Enables a privilege for this process (only works when already running as administrator).
fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES, &mut token) == 0 {
            return false;
        }
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        let w = wide(name);
        let mut ok = LookupPrivilegeValueW(null(), w.as_ptr(), &mut luid) != 0;
        if ok {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
            };
            ok = AdjustTokenPrivileges(token, 0, &tp, 0, null_mut(), null_mut()) != 0
                && GetLastError() != ERROR_NOT_ALL_ASSIGNED;
        }
        CloseHandle(token);
        ok
    }
}

/// Reopens this app as administrator (Windows asks through UAC).
pub fn relaunch_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let (verb, file) = (wide("runas"), wide(&exe.to_string_lossy()));
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), 1) > 32 }
}

pub fn reveal(path: &str) {
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Opens a web address in the default browser.
pub fn open_url(url: &str) {
    let (verb, target) = (wide("open"), wide(url));
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), target.as_ptr(), null(), null(), 1) };
}

/// How the copy of the app that runs from `exe` can be replaced. The installer leaves its uninstaller
/// next to the app; a portable copy has none.
pub fn replaceable(exe: &Path) -> Replace {
    if exe.with_file_name("uninstall.exe").is_file() {
        Replace::Quietly
    } else {
        Replace::No
    }
}

/// Whether Windows is shutting down or the user is signing out.
pub fn shutting_down() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// (bytes, number of items) in the Recycle Bin of drive `root`.
pub fn recycle_info(root: &str) -> (u64, u64) {
    let w = wide(root);
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
    if unsafe { SHQueryRecycleBinW(w.as_ptr(), &mut info) } != 0 {
        return (0, 0);
    }
    (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
}

pub fn empty_recycle(root: &str) {
    let w = wide(root);
    unsafe { SHEmptyRecycleBinW(null_mut(), w.as_ptr(), SHERB_QUIET) };
}

/// Prepares the thread that is going to call the Recycle Bin.
pub fn init_thread() {
    unsafe { CoInitializeEx(null_mut(), 2) };
}

/// Root of a drive, such as `C:\`.
pub fn is_volume_root(path: &str) -> bool {
    path.len() == 3
}

/// Windows can reopen the app as administrator through UAC.
pub const CAN_ELEVATE: bool = true;

/// Root of the drive that holds `path`, used for Recycle Bin queries.
pub fn volume_of(path: &str) -> String {
    path.chars().take(3).collect()
}

/// When running as administrator: allow reading every directory.
pub fn raise_privileges() {
    enable_privilege("SeBackupPrivilege");
}

/// Moves a file or directory to the Recycle Bin. If it does not fit, Windows asks before deleting
/// it for good (the question is attached to the `owner` window).
pub fn trash(path: &str, owner: isize) -> Result<(), String> {
    // The shell strips trailing dots and spaces from names, so it would act on a different item.
    if path.split('\\').any(|c| c.ends_with('.') || c.ends_with(' ')) {
        return Err(t(tr!(
            "The Recycle Bin cannot take names that end in a dot or a space, delete it permanently instead"
        ))
        .into());
    }
    let mut from: Vec<u16> = path.encode_utf16().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: owner as HANDLE,
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: null(),
        fFlags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING,
        fAnyOperationsAborted: 0,
        hNameMappings: null_mut(),
        lpszProgressTitle: null(),
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted != 0 {
        return Err(t(tr!("Cancelled")).into());
    }
    if code != 0 || Path::new(path).exists() {
        return Err(match code {
            0x78 | 5 => t(tr!("Access denied (the file is open, or administrator rights are needed)")).into(),
            0x20 => t(tr!("In use by another program")).into(),
            0x7C | 0xCE => t(tr!("The path is too long for the Recycle Bin, delete it permanently instead")).into(),
            _ => tf(tr!("Could not move to the Recycle Bin (code {code})"), &[("code", &code)]),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_installed_copy_can_be_replaced() {
        let dir = std::env::temp_dir().join(format!("piaz-sweep-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(replaceable(&dir.join("app.exe")), Replace::No);
        std::fs::write(dir.join("uninstall.exe"), "").unwrap();
        assert_eq!(replaceable(&dir.join("app.exe")), Replace::Quietly);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
