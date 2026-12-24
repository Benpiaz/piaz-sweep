//! Updates. The newest GitHub release holds a `latest.json` that names its version. A newer one is
//! downloaded in the background and put in place when the app closes, or at once when the user asks.
//! The updater checks every download against the public key in `tauri.conf.json` before it is used, so
//! a file that was changed on the way or on the release page is refused.

use crate::AppState;
use piaz_sweep_core::i18n::{t, tf};
use piaz_sweep_core::os::{self, Replace};
use piaz_sweep_core::tr;
use serde::Serialize;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

const LOOK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct Updates {
    /// The switch in Settings. Stays off until the window has said what the user chose.
    auto: AtomicBool,
    /// Held while looking, so no version is downloaded twice.
    looking: tauri::async_runtime::Mutex<()>,
    ready: Mutex<Option<Ready>>,
    /// Shared lock on a file, held as long as the app runs. See [`Updates::alone`].
    open: OnceLock<File>,
}

/// A version that is downloaded and checked.
struct Ready {
    update: Update,
    bytes: Vec<u8>,
}

/// A newer version, as the window shows it.
#[derive(Serialize)]
pub struct Found {
    version: String,
    /// "close": goes in by itself when the app closes. "restart": only when the user asks for it.
    /// "download": this copy cannot replace itself.
    how: &'static str,
}

impl Updates {
    /// Marks this copy of the app as open, for every other copy to see.
    pub fn mark_open(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(file) =
            File::options().read(true).write(true).create(true).truncate(false).open(dir.join("open.lock"))
        {
            let _ = file.try_lock_shared();
            let _ = self.open.set(file);
        }
    }

    /// Whether no other window of the app is open. The Windows installer ends every one of them, even
    /// in the middle of a deletion.
    fn alone(&self) -> bool {
        let Some(file) = self.open.get() else { return false };
        // Trading the shared lock for an exclusive one only works when nobody else holds one.
        let _ = file.unlock();
        let alone = file.try_lock().is_ok();
        let _ = file.unlock();
        let _ = file.try_lock_shared();
        alone
    }
}

/// How this copy can be replaced. Never as administrator: the installer would then run with rights it
/// does not need, and maybe for another user.
fn replaceable(app: &AppHandle) -> Replace {
    if app.state::<AppState>().guard.admin {
        return Replace::No;
    }
    std::env::current_exe().map_or(Replace::No, |exe| os::replaceable(&exe))
}

pub fn can_install(app: &AppHandle) -> bool {
    replaceable(app) != Replace::No
}

#[tauri::command]
pub fn set_auto_update(app: AppHandle, on: bool) {
    app.state::<Updates>().auto.store(on, Relaxed);
}

/// Looks for a newer version and, if this copy can install it, downloads it.
#[tauri::command]
pub async fn look_for_update(app: AppHandle) -> Result<Option<Found>, String> {
    let updates = app.state::<Updates>();
    let _one_at_a_time = updates.looking.lock().await;
    // By default the updater hides the window before it starts the installer. If Windows then refuses to
    // start it, the app would go on without a window.
    let updater = app.updater_builder().timeout(LOOK_TIMEOUT).on_before_exit(|| {});
    let looked = async { updater.build()?.check().await }.await;
    let found = looked.map_err(|e| {
        eprintln!("looking for a new version: {e}");
        t(tr!("Could not look for a new version. Check the internet connection and try again."))
    })?;
    let Some(mut update) = found else {
        // Also when a release was taken back after its download.
        *updates.ready.lock().unwrap() = None;
        return Ok(None);
    };
    let version = update.version.clone();
    let how = match replaceable(&app) {
        Replace::No => return Ok(Some(Found { version, how: "download" })),
        Replace::Asking => "restart",
        Replace::Quietly => "close",
    };
    let have = updates.ready.lock().unwrap().as_ref().is_some_and(|r| r.update.version == version);
    if !have {
        update.timeout = Some(DOWNLOAD_TIMEOUT);
        let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| {
            eprintln!("downloading version {version}: {e}");
            tf(tr!("Version {version} could not be downloaded. Try again later."), &[("version", &version)])
        })?;
        *updates.ready.lock().unwrap() = Some(Ready { update, bytes });
    }
    Ok(Some(Found { version, how }))
}

/// Puts the downloaded version in place and opens it.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let installed = tauri::async_runtime::spawn_blocking(move || {
        install(&app, true)?;
        app.restart()
    });
    installed.await.unwrap_or_else(|e| Err(e.to_string()))
}

/// The app is closing: the moment to put a new version in place without disturbing anyone.
pub fn on_exit(app: &AppHandle) {
    // An installer that a shutdown cuts in half could leave a broken app behind.
    if app.state::<Updates>().auto.load(Relaxed) && replaceable(app) == Replace::Quietly && !os::shutting_down() {
        let _ = install(app, false);
    }
}

/// On Windows the installer takes over and this process ends here. On macOS this returns once the new
/// version is in place.
fn install(app: &AppHandle, reopen: bool) -> Result<(), String> {
    let updates = app.state::<Updates>();
    if app.state::<AppState>().busy() {
        return Err(t(tr!("Wait until the scan or deletion has finished")).into());
    }
    if !updates.alone() {
        return Err(t(tr!("Close the other Piaz Sweep windows first")).into());
    }
    // Taken out, so that closing the app cannot start the same installation again.
    let Some(ready) = updates.ready.lock().unwrap().take() else {
        return Err(t(tr!("There is no new version to install")).into());
    };
    let installed = ready.update.clone().restart_after_install(reopen).install(&ready.bytes);
    installed.map_err(|e| {
        eprintln!("installing version {}: {e}", ready.update.version);
        *updates.ready.lock().unwrap() = Some(ready);
        tf(tr!("The new version could not be installed: {error}"), &[("error", &e)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_window_holds_updates_back_until_it_closes() {
        let dir = std::env::temp_dir().join(format!("piaz-sweep-open-{}", std::process::id()));
        let (first, second) = (Updates::default(), Updates::default());
        assert!(!first.alone(), "without the lock nobody knows");
        first.mark_open(&dir);
        assert!(first.alone());
        second.mark_open(&dir);
        assert!(!first.alone());
        assert!(!second.alone());
        assert!(!first.alone(), "asking must not give up the own lock");
        drop(second);
        assert!(first.alone());
        drop(first);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
