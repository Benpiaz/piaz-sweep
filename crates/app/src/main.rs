//! The desktop app: a Tauri window on top of `piaz-sweep-core`. Every command the window may call is here.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod update;

use piaz_sweep_core::analyze::{Group, Row};
use piaz_sweep_core::i18n::{self, t, tf};
use piaz_sweep_core::map::Tile;
use piaz_sweep_core::{delete, guard, os, scan, tr};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    /// Goes up whenever the window gains or loses focus, so a pending memory trim knows if it still applies.
    focus_gen: AtomicU64,
    scan: RwLock<Option<scan::Scan>>,
    job: Mutex<Option<Arc<scan::Progress>>>,
    del: Mutex<Option<Arc<delete::DelCtl>>>,
    /// How many times the Recycle Bin or Trash is being emptied right now.
    emptying: AtomicU64,
    guard: guard::Guard,
}

impl AppState {
    /// Whether something runs that must not be cut off.
    fn busy(&self) -> bool {
        self.job.lock().unwrap().is_some() || self.del.lock().unwrap().is_some() || self.emptying.load(Relaxed) > 0
    }
}

const NO_SCAN: &str = tr!("Nothing has been scanned yet");
const REPO: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Serialize)]
struct Init {
    drives: Vec<os::Drive>,
    admin: bool,
    /// Whether the app can reopen itself as administrator (Windows only).
    can_elevate: bool,
    /// Whether this copy of the app can replace itself with a newer version.
    can_update: bool,
    /// "windows" | "macos" | "linux"
    os: &'static str,
    sep: String,
    home: String,
    /// Not empty: measurement mode. The window scans this path and reports how fast it was.
    perf_root: String,
    version: String,
    lang: &'static str,
    /// (code, name) of every language on offer.
    langs: Vec<(&'static str, &'static str)>,
    /// Translations for the window, keyed by the English text. Empty for English.
    strings: Option<&'static HashMap<&'static str, &'static str>>,
}

#[derive(Serialize, Clone)]
struct Summary {
    root: String,
    is_drive: bool,
    size: u64,
    files: u64,
    dirs: u64,
    denied: u64,
    elapsed_ms: u64,
    total: u64,
    free: u64,
    top: Vec<Row>,
}

#[derive(Serialize, Clone)]
struct ScanTick {
    files: u64,
    dirs: u64,
    bytes: u64,
    current: String,
    elapsed_ms: u64,
}

#[derive(Deserialize)]
struct DelItem {
    path: String,
    size: u64,
}

#[derive(Serialize, Clone)]
struct DelTick {
    done: u64,
    total: u64,
    bytes: u64,
    current: String,
}

#[derive(Serialize, Clone)]
struct Fail {
    path: String,
    error: String,
}

#[derive(Serialize, Clone)]
struct DelDone {
    ok: Vec<String>,
    failed: Vec<Fail>,
    bytes: u64,
    free_before: u64,
    free_after: u64,
    permanent: bool,
    cancelled: bool,
}

fn summarize(sc: &scan::Scan, g: &guard::Guard) -> Summary {
    let (total, free) = os::space(&sc.root);
    let root = &sc.nodes[0];
    let mut top = sc.children(0, g);
    top.truncate(40);
    Summary {
        root: sc.root.clone(),
        is_drive: sc.is_drive,
        size: root.size,
        files: root.files as u64,
        dirs: root.dirs as u64,
        denied: sc.denied,
        elapsed_ms: sc.elapsed_ms,
        total,
        free,
        top,
    }
}

#[tauri::command]
fn init(app: AppHandle, state: State<'_, AppState>, lang: String) -> Init {
    let lang = i18n::set_lang(&lang);
    Init {
        // The one the updater compares with.
        version: app.package_info().version.to_string(),
        lang,
        langs: i18n::languages(),
        strings: i18n::strings(),
        drives: os::drives(),
        admin: state.guard.admin,
        can_elevate: os::CAN_ELEVATE,
        can_update: update::can_install(&app),
        os: std::env::consts::OS,
        sep: std::path::MAIN_SEPARATOR.to_string(),
        home: dirs_home(),
        perf_root: if std::env::var("PIAZ_SWEEP_PERF").is_ok() {
            std::env::var("PIAZ_SWEEP_PERF_ROOT").unwrap_or_else(|_| dirs_home())
        } else {
            String::new()
        },
    }
}

#[tauri::command]
fn start_scan(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    let root = scan::normalize_root(&path)?;
    if !Path::new(&root).is_dir() {
        return Err(tf(tr!("Folder not found: {path}"), &[("path", &root)]));
    }
    let prog = Arc::new(scan::Progress::default());
    {
        let mut job = state.job.lock().unwrap();
        if job.is_some() {
            return Err(t(tr!("A scan is already running")).into());
        }
        *job = Some(prog.clone());
    }
    // Drop the previous result first to give its memory back.
    *state.scan.write().unwrap() = None;

    std::thread::spawn(move || {
        let t0 = Instant::now();
        let finished = Arc::new(AtomicBool::new(false));
        let ticker = {
            let (app, prog, finished) = (app.clone(), prog.clone(), finished.clone());
            std::thread::spawn(move || {
                while !finished.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(120));
                    prog.want_path.store(true, Relaxed);
                    let _ = app.emit(
                        "scan-progress",
                        ScanTick {
                            files: prog.files.load(Relaxed),
                            dirs: prog.dirs.load(Relaxed),
                            bytes: prog.bytes.load(Relaxed),
                            current: prog.current.lock().unwrap().clone(),
                            elapsed_ms: t0.elapsed().as_millis() as u64,
                        },
                    );
                }
            })
        };
        let result = scan::run(&root, prog);
        finished.store(true, Relaxed);
        let _ = ticker.join();

        let state = app.state::<AppState>();
        *state.job.lock().unwrap() = None;
        match result {
            Ok(sc) => {
                let summary = summarize(&sc, &state.guard);
                *state.scan.write().unwrap() = Some(sc);
                let _ = app.emit("scan-done", summary);
            }
            Err(e) => {
                let _ = app.emit("scan-error", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn cancel_scan(state: State<'_, AppState>) {
    if let Some(p) = state.job.lock().unwrap().as_ref() {
        p.cancel.store(true, Relaxed);
    }
}

#[tauri::command(async)]
fn summary(state: State<'_, AppState>) -> Result<Summary, String> {
    let g = state.scan.read().unwrap();
    Ok(summarize(g.as_ref().ok_or(t(NO_SCAN))?, &state.guard))
}

#[tauri::command(async)]
fn children(state: State<'_, AppState>, id: u32) -> Result<Vec<Row>, String> {
    let g = state.scan.read().unwrap();
    Ok(g.as_ref().ok_or(t(NO_SCAN))?.children(id, &state.guard))
}

#[tauri::command(async)]
fn suggestions(state: State<'_, AppState>) -> Result<Vec<Group>, String> {
    let g = state.scan.read().unwrap();
    Ok(g.as_ref().ok_or(t(NO_SCAN))?.suggestions(&state.guard))
}

#[tauri::command(async)]
fn stale(state: State<'_, AppState>, min: u64, days: i64, appdata: bool) -> Result<Vec<Row>, String> {
    let g = state.scan.read().unwrap();
    Ok(g.as_ref().ok_or(t(NO_SCAN))?.stale(&state.guard, min, days, appdata))
}

#[tauri::command(async)]
fn big_files(state: State<'_, AppState>, kind: String, days: i64) -> Result<Vec<Row>, String> {
    let g = state.scan.read().unwrap();
    Ok(g.as_ref().ok_or(t(NO_SCAN))?.big_files(&state.guard, &kind, days))
}

#[tauri::command(async)]
fn apps(state: State<'_, AppState>) -> Result<Vec<Group>, String> {
    let g = state.scan.read().unwrap();
    Ok(g.as_ref().ok_or(t(NO_SCAN))?.apps(&state.guard))
}

/// Nested boxes for the map, starting at a folder path (empty: the whole scan).
#[tauri::command(async)]
fn map(state: State<'_, AppState>, path: String) -> Result<Tile, String> {
    let g = state.scan.read().unwrap();
    let sc = g.as_ref().ok_or(t(NO_SCAN))?;
    let gone = || tf(tr!("Folder not found: {path}"), &[("path", &path)]);
    let id = if path.is_empty() { 0 } else { sc.find(&path).ok_or_else(gone)? };
    sc.map(id, &state.guard).ok_or_else(gone)
}

#[tauri::command]
fn start_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<DelItem>,
    permanent: bool,
) -> Result<(), String> {
    if items.is_empty() {
        return Err(t(tr!("Nothing is selected")).into());
    }
    let ctl = Arc::new(delete::DelCtl::default());
    {
        let mut del = state.del.lock().unwrap();
        if del.is_some() {
            return Err(t(tr!("A deletion is already running")).into());
        }
        *del = Some(ctl.clone());
    }
    let owner = window_handle(&app);

    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if !permanent {
            os::init_thread();
        }
        let kept = delete::outermost(items, |i| &i.path);
        let total = kept.len() as u64;
        let drive = os::volume_of(&kept[0].path);
        let free_before = os::space(&drive).1;

        let finished = Arc::new(AtomicBool::new(false));
        let ticker = {
            let (app, ctl, finished) = (app.clone(), ctl.clone(), finished.clone());
            std::thread::spawn(move || {
                while !finished.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(150));
                    let _ = app.emit(
                        "delete-progress",
                        DelTick {
                            done: ctl.done.load(Relaxed),
                            total,
                            bytes: ctl.bytes.load(Relaxed),
                            current: ctl.current.lock().unwrap().clone(),
                        },
                    );
                }
            })
        };

        let mut ok: Vec<(String, u64)> = Vec::new();
        let mut failed: Vec<Fail> = Vec::new();
        for it in &kept {
            if ctl.cancel.load(Relaxed) {
                break;
            }
            *ctl.current.lock().unwrap() = it.path.clone();
            let (level, why) = state.guard.check(&it.path);
            let res = if level >= guard::LOCKED {
                Err(tf(tr!("Protected: {reason}"), &[("reason", &why)]))
            } else if permanent {
                delete::remove(Path::new(&it.path), &ctl)
            } else {
                os::trash(&it.path, owner).map(|_| {
                    ctl.bytes.fetch_add(it.size, Relaxed);
                })
            };
            match res {
                Ok(()) => ok.push((it.path.clone(), it.size)),
                Err(error) => failed.push(Fail { path: it.path.clone(), error }),
            }
            ctl.done.fetch_add(1, Relaxed);
        }
        finished.store(true, Relaxed);
        let _ = ticker.join();

        // Update the tree in memory, so every list is right without scanning again.
        if let Some(sc) = state.scan.write().unwrap().as_mut() {
            for (path, size) in &ok {
                sc.forget(path, *size);
            }
            for f in &failed {
                let p = Path::new(&f.path);
                if p.is_dir() {
                    let (bytes, files) = delete::measure(p);
                    sc.mark_partial(&f.path, bytes, files);
                }
            }
        }
        let cancelled = ctl.cancel.load(Relaxed);
        *state.del.lock().unwrap() = None;
        let _ = app.emit(
            "delete-done",
            DelDone {
                ok: ok.into_iter().map(|(p, _)| p).collect(),
                failed,
                bytes: ctl.bytes.load(Relaxed),
                free_before,
                free_after: os::space(&drive).1,
                permanent,
                cancelled,
            },
        );
    });
    Ok(())
}

#[tauri::command]
fn cancel_delete(state: State<'_, AppState>) {
    if let Some(c) = state.del.lock().unwrap().as_ref() {
        c.cancel.store(true, Relaxed);
    }
}

#[derive(Serialize)]
struct Bin {
    bytes: u64,
    items: u64,
}

#[tauri::command(async)]
fn recycle(root: String) -> Bin {
    let (bytes, items) = os::recycle_info(&root);
    Bin { bytes, items }
}

#[tauri::command(async)]
fn empty_recycle(state: State<'_, AppState>, root: String) -> Bin {
    state.emptying.fetch_add(1, Relaxed);
    os::empty_recycle(&root);
    state.emptying.fetch_sub(1, Relaxed);
    if let Some(sc) = state.scan.write().unwrap().as_mut() {
        let bin = if cfg!(windows) { scan::join(&root, "$Recycle.Bin") } else { scan::join(&dirs_home(), ".Trash") };
        if let Some(i) = sc.find(&bin) {
            let kids: Vec<String> = sc.kids(i).map(|c| sc.path_of(c)).collect();
            for k in kids {
                sc.forget(&k, 0);
            }
        }
    }
    let (bytes, items) = os::recycle_info(&root);
    Bin { bytes, items }
}

/// Measurement mode (`PIAZ_SWEEP_PERF=<result file>`): the window sends its numbers here, the app saves them and quits.
#[tauri::command]
fn perf_report(app: AppHandle, report: String) {
    println!("PERF {report}");
    if let Ok(path) = std::env::var("PIAZ_SWEEP_PERF") {
        let _ = std::fs::write(path, &report);
    }
    // PIAZ_SWEEP_PERF_HOLD keeps the window open afterwards, to look at the result.
    if std::env::var("PIAZ_SWEEP_PERF_HOLD").is_err() {
        app.exit(0);
    }
}

#[tauri::command]
fn reveal(path: String) {
    os::reveal(&path);
}

/// Opens a page of the project in the browser. Takes a name, not an address, so the window can only
/// ever open these pages.
#[tauri::command]
fn open_page(page: String) {
    match page.as_str() {
        "repo" => os::open_url(REPO),
        "issues" => os::open_url(&format!("{REPO}/issues/new/choose")),
        "releases" => os::open_url(&format!("{REPO}/releases/latest")),
        _ => {}
    }
}

#[tauri::command]
fn relaunch_admin(app: AppHandle) -> bool {
    let ok = os::relaunch_admin();
    if ok {
        // The new window runs from the same files, so no update may replace them now.
        update::set_auto_update(app.clone(), false);
        app.exit(0);
    }
    ok
}

/// How long after losing focus the WebView is asked to release memory.
const IDLE_BEFORE_TRIM: Duration = Duration::from_secs(20);

/// The window gained or lost focus. After a while in the background the WebView is asked to use less
/// memory; as soon as the user comes back it returns to normal.
fn on_focus_change(window: &tauri::Window, focused: bool) {
    let app = window.app_handle().clone();
    let state = app.state::<AppState>();
    let generation = state.focus_gen.fetch_add(1, Relaxed) + 1;
    let Some(w) = app.get_webview_window(window.label()) else { return };
    if focused {
        set_memory_level(&w, false);
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(IDLE_BEFORE_TRIM);
        if app.state::<AppState>().focus_gen.load(Relaxed) == generation {
            set_memory_level(&w, true);
        }
    });
}

/// Windows: sets WebView2's memory target (low in the background, normal in use).
#[cfg(windows)]
fn set_memory_level(window: &tauri::WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    let _ = window.with_webview(move |webview| {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: runs on the UI thread, where WebView2 was created.
        unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                    let _ = core19.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    });
}
/// macOS and Linux: the WebView manages its own memory in the background.
#[cfg(not(windows))]
fn set_memory_level(_: &tauri::WebviewWindow, _: bool) {}

/// The current user's home directory.
fn dirs_home() -> String {
    std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// Handle of the main window, so questions from the Windows Recycle Bin attach to it.
#[cfg(windows)]
fn window_handle(app: &AppHandle) -> isize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0)
}
#[cfg(not(windows))]
fn window_handle(_: &AppHandle) -> isize {
    0
}

fn main() {
    let admin = os::is_admin();
    if admin {
        // Allows reading every folder when running as administrator.
        os::raise_privileges();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Updates::default())
        .manage(AppState {
            focus_gen: AtomicU64::new(0),
            scan: RwLock::new(None),
            job: Mutex::new(None),
            del: Mutex::new(None),
            emptying: AtomicU64::new(0),
            guard: guard::Guard::new(admin),
        })
        .setup(|app| {
            app.state::<update::Updates>().mark_open(&app.path().app_local_data_dir()?);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(focused) = event {
                on_focus_change(window, *focused);
            }
        })
        .invoke_handler(tauri::generate_handler![
            init,
            start_scan,
            cancel_scan,
            summary,
            children,
            suggestions,
            map,
            stale,
            big_files,
            apps,
            start_delete,
            cancel_delete,
            recycle,
            empty_recycle,
            reveal,
            open_page,
            relaunch_admin,
            perf_report,
            update::set_auto_update,
            update::look_for_update,
            update::install_update
        ])
        .build(tauri::generate_context!())
        .expect("Piaz Sweep could not start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                update::on_exit(app);
            }
        });
}
