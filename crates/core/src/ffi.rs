//! The few Win32 declarations the app needs. Built for 64-bit Windows only.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

pub const ERROR_NO_MORE_FILES: u32 = 18;
pub const ERROR_NOT_ALL_ASSIGNED: u32 = 1300;

pub const FILE_LIST_DIRECTORY: u32 = 0x0001;
pub const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
pub const SYNCHRONIZE: u32 = 0x0010_0000;
pub const FILE_DIRECTORY_FILE: u32 = 0x1;
pub const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
pub const FILE_OPEN_FOR_BACKUP_INTENT: u32 = 0x4000;
pub const OBJ_CASE_INSENSITIVE: u32 = 0x40;

pub const ATTR_DIR: u32 = 0x10;
pub const ATTR_REPARSE: u32 = 0x400;

pub const FILE_ID_BOTH_DIRECTORY_INFO: i32 = 10;
pub const FILE_ID_BOTH_DIRECTORY_RESTART_INFO: i32 = 11;

pub const DRIVE_REMOVABLE: u32 = 2;
pub const DRIVE_FIXED: u32 = 3;

pub const TOKEN_ADJUST_PRIVILEGES: u32 = 0x20;
pub const TOKEN_QUERY: u32 = 0x08;
pub const TOKEN_ELEVATION_CLASS: i32 = 20;
pub const SE_PRIVILEGE_ENABLED: u32 = 2;

pub const FO_DELETE: u32 = 3;
pub const FOF_SILENT: u16 = 0x0004;
pub const FOF_NOCONFIRMATION: u16 = 0x0010;
pub const FOF_ALLOWUNDO: u16 = 0x0040;
pub const FOF_NOERRORUI: u16 = 0x0400;
pub const FOF_WANTNUKEWARNING: u16 = 0x4000;

pub const SM_SHUTTINGDOWN: i32 = 0x2000;

pub const SHERB_QUIET: u32 = 0x1 | 0x2 | 0x4;

/// One directory entry, as returned by `GetFileInformationByHandleEx`.
#[repr(C)]
pub struct FILE_ID_BOTH_DIR_INFO {
    pub NextEntryOffset: u32,
    pub FileIndex: u32,
    pub CreationTime: i64,
    pub LastAccessTime: i64,
    pub LastWriteTime: i64,
    pub ChangeTime: i64,
    pub EndOfFile: i64,
    pub AllocationSize: i64,
    pub FileAttributes: u32,
    pub FileNameLength: u32,
    pub EaSize: u32,
    pub ShortNameLength: i8,
    pub ShortName: [u16; 12],
    pub FileId: i64,
    pub FileName: [u16; 1],
}

#[repr(C)]
pub struct UNICODE_STRING {
    pub Length: u16,
    pub MaximumLength: u16,
    pub Buffer: *const u16,
}

#[repr(C)]
pub struct OBJECT_ATTRIBUTES {
    pub Length: u32,
    pub RootDirectory: HANDLE,
    pub ObjectName: *const UNICODE_STRING,
    pub Attributes: u32,
    pub SecurityDescriptor: *const c_void,
    pub SecurityQualityOfService: *const c_void,
}

#[repr(C)]
pub struct IO_STATUS_BLOCK {
    pub Status: isize,
    pub Information: usize,
}

#[repr(C)]
pub struct LUID {
    pub LowPart: u32,
    pub HighPart: i32,
}

#[repr(C)]
pub struct LUID_AND_ATTRIBUTES {
    pub Luid: LUID,
    pub Attributes: u32,
}

#[repr(C)]
pub struct TOKEN_PRIVILEGES {
    pub PrivilegeCount: u32,
    pub Privileges: [LUID_AND_ATTRIBUTES; 1],
}

#[repr(C)]
pub struct SHFILEOPSTRUCTW {
    pub hwnd: HANDLE,
    pub wFunc: u32,
    pub pFrom: *const u16,
    pub pTo: *const u16,
    pub fFlags: u16,
    pub fAnyOperationsAborted: i32,
    pub hNameMappings: *mut c_void,
    pub lpszProgressTitle: *const u16,
}

#[repr(C)]
pub struct SHQUERYRBINFO {
    pub cbSize: u32,
    pub i64Size: i64,
    pub i64NumItems: i64,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: HANDLE,
    ) -> HANDLE;
    pub fn CloseHandle(h: HANDLE) -> i32;
    pub fn GetLastError() -> u32;
    pub fn GetFileInformationByHandleEx(h: HANDLE, class: i32, buf: *mut c_void, size: u32) -> i32;
    pub fn GetLogicalDrives() -> u32;
    pub fn GetDriveTypeW(root: *const u16) -> u32;
    pub fn GetVolumeInformationW(
        root: *const u16,
        name: *mut u16,
        name_len: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        fs_name: *mut u16,
        fs_name_len: u32,
    ) -> i32;
    pub fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    pub fn GetCurrentProcess() -> HANDLE;
}

#[link(name = "ntdll")]
extern "system" {
    pub fn NtOpenFile(
        handle: *mut HANDLE,
        access: u32,
        attributes: *const OBJECT_ATTRIBUTES,
        status_block: *mut IO_STATUS_BLOCK,
        share: u32,
        options: u32,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn OpenProcessToken(process: HANDLE, access: u32, token: *mut HANDLE) -> i32;
    pub fn GetTokenInformation(token: HANDLE, class: i32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
    pub fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut LUID) -> i32;
    pub fn AdjustTokenPrivileges(
        token: HANDLE,
        disable_all: i32,
        new_state: *const TOKEN_PRIVILEGES,
        len: u32,
        previous: *mut c_void,
        ret: *mut u32,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHFileOperationW(op: *mut SHFILEOPSTRUCTW) -> i32;
    pub fn SHEmptyRecycleBinW(hwnd: HANDLE, root: *const u16, flags: u32) -> i32;
    pub fn SHQueryRecycleBinW(root: *const u16, info: *mut SHQUERYRBINFO) -> i32;
    pub fn ShellExecuteW(
        hwnd: HANDLE,
        operation: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "user32")]
extern "system" {
    pub fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
}
