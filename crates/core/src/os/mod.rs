//! The operating system: drives, privileges, Trash, file manager.
//! Each platform has its own file with the same set of functions.

use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct Drive {
    /// Root path to scan, such as `C:\` or `/`.
    pub root: String,
    /// Short display name, such as `C:` or `Macintosh HD`.
    pub name: String,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
}

#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(not(windows))]
#[path = "unix.rs"]
mod imp;

pub use imp::*;
