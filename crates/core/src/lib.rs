//! The engine of Piaz Sweep: scanning, analysis, protection rules and deletion.
//!
//! It knows nothing about the window. The desktop app and the command line both sit on top of it.

pub mod analyze;
pub mod delete;
#[cfg(windows)]
mod ffi;
pub mod format;
pub mod guard;
pub mod i18n;
pub mod map;
pub mod os;
pub mod scan;
pub mod selftest;
