//! Answers questions about a scanned tree: subfolders, cleanup suggestions, unused items, large files, apps, map.

use crate::guard::{is_cache_name, Base, Guard, CAUTION, LOCKED, OK};
use crate::i18n::{t, tf};
use crate::scan::*;
use crate::tr;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::MAIN_SEPARATOR as SEP;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;
const DAY: i64 = 86_400;
const FRESH_NOTE: &str = tr!("Changed within the last 24 hours");
const VDISK_NOTE: &str =
    tr!("Virtual disk of Docker, WSL or a virtual machine: deleting it destroys everything inside");

#[derive(Serialize, Clone, Default)]
pub struct Row {
    pub path: String,
    pub name: String,
    /// "dir" | "file" | "link" | "rest"
    pub kind: &'static str,
    pub id: Option<u32>,
    pub size: u64,
    /// Bytes that also have a hard link elsewhere (not part of `size`).
    pub hard: u64,
    pub files: u64,
    pub mtime: i64,
    pub expandable: bool,
    /// 0 = safe to delete, 1 = think first, 2 = locked
    pub prot: u8,
    pub why: String,
    pub denied: bool,
    pub tag: String,
}

#[derive(Serialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub risk: u8,
    /// The age of each item matters in this group (shows the "select old items" button).
    pub aged: bool,
    pub total: u64,
    pub items: Vec<Row>,
}

enum M {
    Whole,
    Kids,
}

/// (group, anchor, path below it written with `/`, how to collect, label).
struct Known(&'static str, Base, &'static str, M, &'static str);

/// Well-known cache locations on Windows and macOS. An entry whose anchor does not exist on the
/// running system is skipped. `Kids`: every subfolder is an item of its own and the parent folder
/// stays. A specific entry has to come before the one that contains it.
const KNOWN: &[Known] = &[
    // Developer tools
    Known("devcache", Base::Local, "npm-cache", M::Whole, "npm cache"),
    Known("devcache", Base::Roaming, "npm-cache", M::Whole, tr!("npm cache (old location)")),
    Known("devcache", Base::Home, ".npm/_cacache", M::Whole, "npm cache"),
    Known("devcache", Base::Local, "pnpm/store", M::Whole, "pnpm store"),
    Known("devcache", Base::Local, "pnpm-cache", M::Whole, "pnpm cache"),
    Known("devcache", Base::Library, "pnpm/store", M::Whole, "pnpm store"),
    Known("devcache", Base::Library, "Caches/pnpm", M::Whole, "pnpm cache"),
    Known("devcache", Base::Local, "Yarn/Cache", M::Whole, "Yarn cache"),
    Known("devcache", Base::Library, "Caches/Yarn", M::Whole, "Yarn cache"),
    Known("devcache", Base::Home, ".bun/install/cache", M::Whole, "Bun cache"),
    Known("devcache", Base::Local, "pip/cache", M::Whole, "pip cache"),
    Known("devcache", Base::Library, "Caches/pip", M::Whole, "pip cache"),
    Known("devcache", Base::Local, "uv/cache", M::Whole, "uv cache"),
    Known("devcache", Base::Home, ".cache/uv", M::Whole, "uv cache"),
    Known("devcache", Base::Home, ".cargo/registry", M::Whole, tr!("Cargo registry (downloaded crates)")),
    Known("devcache", Base::Home, ".cargo/git", M::Whole, "Cargo git"),
    Known("devcache", Base::Home, ".gradle/caches", M::Whole, "Gradle cache"),
    Known("devcache", Base::Home, ".m2/repository", M::Whole, "Maven repository"),
    Known("devcache", Base::Home, ".nuget/packages", M::Whole, "NuGet packages"),
    Known("devcache", Base::Home, "go/pkg/mod", M::Whole, "Go module cache"),
    Known("devcache", Base::Local, "go-build", M::Whole, "Go build cache"),
    Known("devcache", Base::Library, "Caches/go-build", M::Whole, "Go build cache"),
    Known("devcache", Base::Local, "node-gyp", M::Whole, "node-gyp"),
    Known("devcache", Base::Local, "deno", M::Whole, "Deno cache"),
    Known("devcache", Base::Library, "Caches/deno", M::Whole, "Deno cache"),
    Known("devcache", Base::Local, "electron/Cache", M::Whole, tr!("Electron (downloads)")),
    Known("devcache", Base::Library, "Caches/electron", M::Whole, tr!("Electron (downloads)")),
    Known("devcache", Base::Local, "electron-builder/Cache", M::Whole, "electron-builder cache"),
    Known("devcache", Base::Local, "Cypress/Cache", M::Whole, "Cypress cache"),
    Known("devcache", Base::Library, "Caches/Cypress", M::Whole, "Cypress cache"),
    Known("devcache", Base::Home, ".cache/puppeteer", M::Kids, "Puppeteer"),
    Known("devcache", Base::Local, "ms-playwright", M::Kids, "Playwright"),
    Known("devcache", Base::Library, "Caches/ms-playwright", M::Kids, "Playwright"),
    Known("devcache", Base::Local, "Microsoft/TypeScript", M::Whole, "TypeScript cache"),
    Known("devcache", Base::Library, "Caches/Homebrew", M::Whole, tr!("Homebrew (downloads)")),
    Known("devcache", Base::Library, "Caches/CocoaPods", M::Whole, "CocoaPods cache"),
    Known("devcache", Base::Library, "Developer/Xcode/iOS DeviceSupport", M::Kids, "Xcode DeviceSupport"),
    Known("devcache", Base::Library, "Developer/CoreSimulator/Caches", M::Whole, tr!("iOS Simulator cache")),
    Known("build", Base::Library, "Developer/Xcode/DerivedData", M::Kids, "Xcode DerivedData"),
    // AI models
    Known("models", Base::Home, ".cache/huggingface/hub", M::Kids, "HuggingFace"),
    Known("models", Base::Home, ".cache/huggingface/xet", M::Whole, "HuggingFace xet cache"),
    Known("models", Base::Home, ".cache/torch", M::Whole, "Torch hub"),
    Known("models", Base::Home, ".cache/whisper", M::Whole, "Whisper"),
    Known("models", Base::Home, ".cache/modelscope", M::Whole, "ModelScope"),
    Known("models", Base::Home, ".ollama/models", M::Whole, "Ollama"),
    Known("models", Base::Home, ".lmstudio/models", M::Kids, "LM Studio"),
    // CapCut
    Known("capcut", Base::Local, "CapCut/User Data/Cache", M::Whole, tr!("CapCut cache")),
    Known(
        "capcut",
        Base::Local,
        "CapCut/User Data/Projects/com.lveditor.draft/.recycle_bin",
        M::Whole,
        tr!("Projects deleted in CapCut"),
    ),
    Known("capcut", Base::Home, "Movies/CapCut/User Data/Cache", M::Whole, tr!("CapCut cache")),
    Known(
        "capcut",
        Base::Home,
        "Movies/CapCut/User Data/Projects/com.lveditor.draft/.recycle_bin",
        M::Whole,
        tr!("Projects deleted in CapCut"),
    ),
    // Operating system
    Known("system", Base::Win, "SoftwareDistribution/Download", M::Kids, tr!("Downloaded Windows updates")),
    Known("system", Base::Win, "Logs", M::Kids, tr!("Windows logs")),
    Known("system", Base::Win, "Minidump", M::Kids, tr!("Crash dump")),
    Known("system", Base::Win, "LiveKernelReports", M::Kids, tr!("Crash dump")),
    Known(
        "system",
        Base::Win,
        "ServiceProfiles/NetworkService/AppData/Local/Microsoft/Windows/DeliveryOptimization/Cache",
        M::Kids,
        "Delivery Optimization",
    ),
    Known("system", Base::ProgramData, "Microsoft/Windows/WER", M::Kids, tr!("Error reports")),
    Known(
        "system",
        Base::ProgramData,
        "NVIDIA Corporation/Downloader",
        M::Whole,
        tr!("Downloaded NVIDIA driver installers"),
    ),
    Known("system", Base::Local, "CrashDumps", M::Whole, tr!("App crash dumps")),
    Known("system", Base::Local, "D3DSCache", M::Whole, tr!("DirectX shader cache")),
    Known("system", Base::Local, "NVIDIA/DXCache", M::Whole, tr!("NVIDIA shader cache (DX)")),
    Known("system", Base::Local, "NVIDIA/GLCache", M::Whole, tr!("NVIDIA shader cache (GL)")),
    Known("system", Base::Local, "Microsoft/Windows/INetCache", M::Whole, tr!("Windows internet cache")),
    Known("system", Base::Library, "Logs", M::Kids, tr!("Log")),
    // Device backups (macOS)
    Known("backup", Base::Library, "Application Support/MobileSync/Backup", M::Kids, tr!("iPhone/iPad backup")),
    // Per-app caches (macOS): every folder in ~/Library/Caches belongs to one app.
    Known("appcache", Base::Library, "Caches", M::Kids, ""),
];

fn cat_meta(id: &str) -> (&'static str, &'static str, u8, bool) {
    match id {
        "temp" => (tr!("Temporary files"), tr!("Left behind by the system and apps, unchanged for more than a day."), OK, false),
        "tempnew" => (
            tr!("Recent temporary files (under a day old)"),
            tr!("An app may still be using these. Delete them only once that work is done; open files are skipped."),
            CAUTION,
            false,
        ),
        "appcache" => (
            tr!("App and browser caches"),
            tr!("Apps recreate these when needed. Close the app first; open files are skipped."),
            OK,
            false,
        ),
        "capcut" => (
            "CapCut",
            tr!("Cache, projects deleted inside CapCut, and old versions of the app. Your current projects are not touched. Close CapCut first."),
            OK,
            false,
        ),
        "devcache" => (
            tr!("Developer tool caches"),
            tr!("npm, pnpm, uv, pip, cargo, Playwright… The tools download these again when needed."),
            OK,
            false,
        ),
        "build" => (
            tr!("Build folders"),
            tr!("Rust target, .next, .turbo, DerivedData… Recreated by the next build. The date is when the project last changed."),
            OK,
            true,
        ),
        "deps" => (
            "node_modules",
            tr!("Reinstall with npm, pnpm or bun install. The date is when the project last changed."),
            OK,
            true,
        ),
        "venv" => (
            tr!("Python environments (venv)"),
            tr!("Recreate with pip or uv. Environments with large packages such as torch take a while to download again."),
            CAUTION,
            true,
        ),
        "models" => (tr!("Downloaded AI models"), tr!("Hugging Face, Ollama, LM Studio, Torch. Can be downloaded again, slowly."), CAUTION, true),
        "system" => (
            tr!("System: old updates, logs, crash dumps"),
            tr!("Updates that are already installed, logs and error reports. Items in system folders need administrator rights."),
            OK,
            false,
        ),
        "backup" => (
            tr!("iPhone and iPad backups"),
            tr!("Device backups stored on this computer. Delete only those of devices you no longer use or that are backed up to iCloud."),
            CAUTION,
            true,
        ),
        "installers" => (tr!("Old installers in Downloads"), tr!("exe, msi, dmg, pkg and iso files downloaded more than 30 days ago."), CAUTION, true),
        _ => (
            tr!("View only: system files and virtual disks"),
            tr!("These cannot be deleted here. The note on each item says how to shrink it."),
            LOCKED,
            false,
        ),
    }
}

fn ext_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

fn kind_of(name: &str) -> &'static str {
    match ext_of(name).as_str() {
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mxf" | "ts" | "mts" | "braw" | "wav"
        | "flac" | "mp3" | "aac" | "m4a" | "psd" | "psb" | "tif" | "tiff" | "exr" | "aep" | "prproj" => "media",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "zst" | "xz" | "bz2" | "cab" | "exe" | "msi" | "msix"
        | "msixbundle" | "appx" | "iso" | "img" | "dmg" | "pkg" | "apk" | "ipa" => "pack",
        "vhdx" | "vhd" | "vmdk" | "vdi" | "qcow2" | "wim" | "esd" | "raw" | "sparseimage" | "hds" => "disk",
        "safetensors" | "gguf" | "ckpt" | "pt" | "pth" | "onnx" | "h5" | "tflite" | "bin" | "engine" | "mlmodel" => {
            "model"
        }
        _ => "other",
    }
}

fn put(cats: &mut Vec<(&'static str, Vec<Row>)>, cat: &'static str, row: Row) {
    match cats.iter_mut().find(|c| c.0 == cat) {
        Some(c) => c.1.push(row),
        None => cats.push((cat, vec![row])),
    }
}

/// App name taken from an app data path: `AppData\Local\Google\Chrome\...` → `Google\Chrome`,
/// `Library/Application Support/Code/...` → `Code`.
fn app_label(path: &str) -> String {
    let comps: Vec<&str> = path.split(SEP).collect();
    let marker = if cfg!(windows) { "appdata" } else { "library" };
    let Some(i) = comps.iter().position(|c| c.eq_ignore_ascii_case(marker)) else {
        return comps.last().copied().unwrap_or("").to_string();
    };
    let first = comps.get(i + 2).copied().unwrap_or("");
    let vendor = matches!(
        first.to_lowercase().as_str(),
        "google"
            | "microsoft"
            | "bravesoftware"
            | "mozilla"
            | "perplexity"
            | "nvidia corporation"
            | "nvidia"
            | "jetbrains"
            | "adobe"
            | "opera software"
            | "programs"
            | "packages"
    );
    match comps.get(i + 3) {
        Some(second) if vendor && comps.len() > i + 4 => format!("{first}{SEP}{second}"),
        _ => first.to_string(),
    }
}

/// Key used to group an app's folders: drops the leading dot, `.app`, and the prefix of bundle ids like `com.x.Name`.
fn app_key(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut s = lower.trim_start_matches('.').trim_end_matches(".app");
    if ["com.", "org.", "net.", "io.", "app.", "dev.", "co."].iter().any(|p| s.starts_with(p))
        && s.matches('.').count() >= 2
    {
        s = s.rsplit('.').next().unwrap_or(s);
    }
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Scan {
    pub fn dir_row(&self, i: u32, g: &Guard) -> Row {
        let n = &self.nodes[i as usize];
        let path = self.path_of(i);
        let (prot, why) = g.check(&path);
        let link = n.flags & F_REPARSE != 0;
        let mut why = why.to_string();
        if n.flags & F_PARTIAL != 0 {
            why = t(tr!("Only partly deleted, the rest is in use. Scan again for details.")).into();
        }
        Row {
            name: self.name(i).to_string(),
            kind: if link { "link" } else { "dir" },
            id: Some(i),
            size: self.fsize(i),
            hard: self.hard(i),
            files: n.files as u64,
            mtime: self.stamp(n),
            expandable: !link && (n.child_count > 0 || n.own_files > 0),
            prot,
            why,
            denied: n.flags & F_DENIED != 0,
            tag: if link { t(tr!("link")).into() } else { String::new() },
            path,
        }
    }

    pub(crate) fn big_row(&self, b: &BigFile, g: &Guard) -> Row {
        let path = join(&self.path_of(b.dir), &b.name);
        let (mut prot, mut why) = g.check(&path);
        let ext = ext_of(&b.name);
        if prot < LOCKED && matches!(ext.as_str(), "vhdx" | "vhd" | "vmdk") {
            (prot, why) = (CAUTION, t(VDISK_NOTE));
        }
        Row {
            name: b.name.to_string(),
            kind: "file",
            size: b.size,
            hard: if b.hard { b.size } else { 0 },
            files: 1,
            mtime: b.stamp,
            prot,
            why: why.to_string(),
            tag: ext.to_uppercase(),
            path,
            ..Default::default()
        }
    }

    /// Subfolders (from the tree) and files (read from disk right now), largest first.
    pub fn children(&self, id: u32, g: &Guard) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        if id as usize >= self.nodes.len() {
            return rows;
        }
        for c in self.kids(id) {
            if self.nodes[c as usize].flags & F_DELETED == 0 {
                rows.push(self.dir_row(c, g));
            }
        }
        let dir = self.path_of(id);
        list_files(&dir, |name, alloc, stamp| {
            let path = join(&dir, &name);
            let (prot, why) = g.check(&path);
            rows.push(Row {
                kind: "file",
                size: alloc,
                files: 1,
                mtime: stamp,
                prot,
                why: why.to_string(),
                name,
                path,
                ..Default::default()
            });
        });
        rows.sort_unstable_by_key(|x| std::cmp::Reverse(x.size));
        const CAP: usize = 2000;
        if rows.len() > CAP {
            let rest = rows.split_off(CAP);
            rows.push(Row {
                name: tf(tr!("… and {n} smaller items"), &[("n", &rest.len())]),
                kind: "rest",
                size: rest.iter().map(|r| r.size).sum(),
                prot: LOCKED,
                path: join(&dir, "…"),
                ..Default::default()
            });
        }
        rows
    }

    /// When a project last changed, ignoring generated folders (node_modules, target, venv…) and `.git`.
    fn project_stamp(&self, artifact: u32) -> i64 {
        let own = self.stamp(&self.nodes[artifact as usize]);
        let p = self.nodes[artifact as usize].parent;
        if p == NONE {
            return own;
        }
        let mut newest = self.nodes[p as usize].own_newest;
        for c in self.kids(p) {
            let n = &self.nodes[c as usize];
            if c == artifact || n.flags & (F_DELETED | F_CACHEDIR | F_PYVENV) != 0 {
                continue;
            }
            let name = self.name(c).to_lowercase();
            if matches!(name.as_str(), "node_modules" | ".next" | ".turbo" | "dist" | "build" | "__pycache__" | ".git")
            {
                continue;
            }
            newest = newest.max(n.newest);
        }
        if newest > 0 {
            newest as i64
        } else {
            own
        }
    }

    fn project_name(&self, artifact: u32) -> String {
        let p = self.nodes[artifact as usize].parent;
        if p == NONE || p == 0 {
            return self.root.clone();
        }
        let pn = &self.nodes[p as usize];
        if self.name(p).eq_ignore_ascii_case("src-tauri") && pn.parent != 0 && pn.parent != NONE {
            return format!("{}{SEP}{}", self.name(pn.parent), self.name(p));
        }
        self.name(p).to_string()
    }

    pub fn suggestions(&self, g: &Guard) -> Vec<Group> {
        let now = now_unix();
        let mut cats: Vec<(&'static str, Vec<Row>)> = Vec::new();
        let mut claimed: HashSet<u32> = HashSet::new();
        let root = self.root.trim_end_matches(SEP).to_string();

        // 1. Known cache locations.
        for k in KNOWN {
            let base = g.base(k.1);
            if base.is_empty() {
                continue;
            }
            let rel = k.2.replace('/', std::path::MAIN_SEPARATOR_STR);
            let Some(top) = self.find(&format!("{base}{SEP}{rel}")) else { continue };
            let whole = matches!(k.3, M::Whole);
            let already = !claimed.insert(top);
            if whole && already {
                continue;
            }
            let ids: Vec<u32> = if whole { vec![top] } else { self.kids(top).collect() };
            for c in ids {
                let n = &self.nodes[c as usize];
                if n.flags & (F_DELETED | F_REPARSE) != 0 || self.fsize(c) < 5 * MB || (c != top && !claimed.insert(c))
                {
                    continue;
                }
                let mut r = self.dir_row(c, g);
                if r.prot >= LOCKED {
                    continue;
                }
                r.prot = cat_meta(k.0).2;
                r.why.clear();
                if whole {
                    r.name = t(k.4).to_string();
                } else {
                    r.tag = t(k.4).to_string();
                }
                put(&mut cats, k.0, r);
            }
        }
        if cfg!(windows) {
            if let Some(i) = self.find(&format!("{root}{SEP}NVIDIA")) {
                if claimed.insert(i) && self.fsize(i) >= 5 * MB {
                    let mut r = self.dir_row(i, g);
                    r.name = t(tr!("Unpacked NVIDIA installer")).into();
                    r.prot = OK;
                    r.why.clear();
                    put(&mut cats, "system", r);
                }
            }
        }

        // 2. Temporary folders.
        for (dir, is_user) in g.temp_dirs() {
            let Some(tmp) = self.find(&dir) else { continue };
            claimed.insert(tmp);
            for c in self.kids(tmp) {
                let n = &self.nodes[c as usize];
                if n.flags & F_DELETED != 0 {
                    continue;
                }
                if is_user && self.name(c).eq_ignore_ascii_case("claude") {
                    // Temp folders of Claude Code sessions: only those idle for more than 3 days.
                    for proj in self.kids(c) {
                        for sess in self.kids(proj) {
                            let sn = &self.nodes[sess as usize];
                            if sn.flags & F_DELETED == 0 && self.fsize(sess) >= MB && self.stamp(sn) < now - 3 * DAY {
                                let mut r = self.dir_row(sess, g);
                                r.tag = t(tr!("old Claude session")).into();
                                put(&mut cats, "temp", r);
                            }
                        }
                    }
                    continue;
                }
                let fresh = self.stamp(n) >= now - DAY;
                let floor = if fresh { 50 * MB } else { MB };
                if self.fsize(c) >= floor {
                    let mut r = self.dir_row(c, g);
                    if r.prot < LOCKED {
                        r.prot = if fresh { CAUTION } else { OK };
                        r.why = if fresh { t(FRESH_NOTE).into() } else { String::new() };
                        put(&mut cats, if fresh { "tempnew" } else { "temp" }, r);
                    }
                }
            }
            let real = self.path_of(tmp);
            list_files(&real, |name, alloc, stamp| {
                let fresh = stamp >= now - DAY;
                let floor = if fresh { 50 * MB } else { MB };
                if alloc >= floor {
                    put(
                        &mut cats,
                        if fresh { "tempnew" } else { "temp" },
                        Row {
                            path: join(&real, &name),
                            name,
                            kind: "file",
                            size: alloc,
                            files: 1,
                            mtime: stamp,
                            prot: if fresh { CAUTION } else { OK },
                            why: if fresh { t(FRESH_NOTE).into() } else { String::new() },
                            ..Default::default()
                        },
                    );
                }
            });
        }

        // 3. Old CapCut versions (Windows): keep the one with the highest version number.
        let local = g.base(Base::Local);
        if !local.is_empty() {
            if let Some(apps) = self.find(&format!("{local}{SEP}capcut{SEP}apps")) {
                let ver = |s: &str| -> Option<Vec<u32>> { s.split('.').map(|p| p.parse::<u32>().ok()).collect() };
                let mut vers: Vec<(Vec<u32>, u32)> = self
                    .kids(apps)
                    .filter(|&c| self.nodes[c as usize].flags & F_DELETED == 0)
                    .filter_map(|c| ver(self.name(c)).map(|v| (v, c)))
                    .collect();
                vers.sort();
                vers.pop();
                for (_, c) in vers {
                    let mut r = self.dir_row(c, g);
                    r.name = tf(tr!("CapCut {version} (old version)"), &[("version", &self.name(c))]);
                    r.prot = OK;
                    r.why.clear();
                    claimed.insert(c);
                    put(&mut cats, "capcut", r);
                }
            }
        }

        // 4. Pattern search over the whole tree: node_modules, Rust target, venv, caches inside app data.
        const IN_APPDATA: u8 = 1;
        const IN_DOT: u8 = 2;
        const PROJ_OK: u8 = 4;
        let home_id = self.find(&g.home);
        let appdata = g.appdata();
        let appdata_id = self.find(&appdata);
        let mut skip: HashSet<u32> = g.system_roots().iter().filter_map(|p| self.find(p)).collect();
        skip.extend(
            ["$recycle.bin", "system volume information", ".trashes"]
                .iter()
                .filter_map(|n| self.find(&format!("{root}{SEP}{n}"))),
        );
        let root_lc = root.to_lowercase();
        let start = if !g.home.is_empty() && (root_lc == appdata || root_lc.starts_with(&format!("{appdata}{SEP}"))) {
            IN_APPDATA
        } else {
            0
        };
        let mut stack: Vec<(u32, u8)> = vec![(0, start)];
        while let Some((i, ctx)) = stack.pop() {
            let n = &self.nodes[i as usize];
            if n.flags & (F_DELETED | F_REPARSE) != 0 || self.fsize(i) < 20 * MB {
                continue;
            }
            if i != 0 {
                if skip.contains(&i) || claimed.contains(&i) {
                    continue;
                }
                let name = self.name(i).to_lowercase();
                if name == ".git" {
                    continue;
                }
                if ctx & IN_APPDATA != 0 {
                    if is_cache_name(&name) {
                        let mut r = self.dir_row(i, g);
                        if r.prot < LOCKED {
                            r.prot = OK;
                            r.why.clear();
                            r.name = app_label(&r.path);
                            r.tag = self.name(i).to_string();
                            put(&mut cats, "appcache", r);
                        }
                        continue;
                    }
                } else if ctx & IN_DOT == 0 || ctx & PROJ_OK != 0 {
                    let parent_flags = self.nodes[n.parent as usize].flags;
                    let cat = if name == "node_modules" {
                        Some("deps")
                    } else if n.flags & F_CACHEDIR != 0 && (name.starts_with("target") || n.flags & F_RUSTC != 0) {
                        Some("build")
                    } else if n.flags & F_PYVENV != 0 {
                        Some("venv")
                    } else if matches!(name.as_str(), "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache")
                        || (parent_flags & F_PKGJSON != 0
                            && matches!(
                                name.as_str(),
                                ".next" | ".turbo" | ".nuxt" | ".svelte-kit" | ".parcel-cache" | ".angular"
                            ))
                    {
                        Some("build")
                    } else {
                        None
                    };
                    if let Some(cat) = cat {
                        let mut r = self.dir_row(i, g);
                        if r.prot < LOCKED {
                            r.prot = cat_meta(cat).2;
                            r.why.clear();
                            r.name = self.project_name(i);
                            r.tag = self.name(i).to_string();
                            r.mtime = self.project_stamp(i);
                            put(&mut cats, cat, r);
                        }
                        continue;
                    }
                }
            }
            for c in self.kids(i) {
                let mut cx = ctx;
                if Some(i) == home_id {
                    if Some(c) == appdata_id {
                        cx |= IN_APPDATA;
                    } else if self.name(c).starts_with('.') {
                        // Dot folders in the home directory belong to tools (.vscode, .claude, .bun…): a
                        // node_modules in there is part of the tool, unless it is below worktrees or projects.
                        cx |= IN_DOT;
                    }
                } else if ctx & IN_DOT != 0 && ctx & PROJ_OK == 0 {
                    let cn = self.name(c).to_lowercase();
                    if cn == "worktrees" || cn == "projects" {
                        cx |= PROJ_OK;
                    }
                }
                stack.push((c, cx));
            }
        }

        // 5. Large files: old installers in Downloads, crash dumps, and view-only items.
        let downloads = self.find(&format!("{}{SEP}downloads", g.home));
        let win_id = self.find(g.base(Base::Win));
        let vm_id = self.find("/private/var/vm");
        for b in &self.big {
            if b.deleted || self.is_gone(b.dir) {
                continue;
            }
            let lname = b.name.to_lowercase();
            let ext = ext_of(&b.name);
            if cfg!(windows) && b.dir == 0 && matches!(lname.as_str(), "pagefile.sys" | "hiberfil.sys" | "swapfile.sys")
            {
                let mut r = self.big_row(b, g);
                r.prot = LOCKED;
                r.why = match lname.as_str() {
                    "hiberfil.sys" => t(tr!("Hibernation file. If you never hibernate, turn it off with `powercfg /h off` as administrator.")),
                    _ => t(tr!("Virtual memory. Its size is set in Settings → System → About → Advanced system settings → Performance → Virtual memory.")),
                }
                .into();
                put(&mut cats, "info", r);
            } else if vm_id == Some(b.dir) {
                let mut r = self.big_row(b, g);
                r.prot = LOCKED;
                r.why = t(tr!(
                    "Virtual memory and sleep image of macOS. The system manages them; restarting shrinks them."
                ))
                .into();
                put(&mut cats, "info", r);
            } else if win_id.is_some() && win_id == Some(b.dir) && lname == "memory.dmp" {
                let mut r = self.big_row(b, g);
                r.name = t(tr!("Memory dump of a Windows crash (MEMORY.DMP)")).into();
                r.prot = OK;
                r.why.clear();
                put(&mut cats, "system", r);
            } else if (matches!(ext.as_str(), "vhdx" | "vhd" | "vmdk") || lname == "docker.raw") && b.size >= GB {
                let mut r = self.big_row(b, g);
                r.prot = LOCKED;
                r.why = t(tr!("Virtual disk of Docker, WSL or a virtual machine. Deleting data inside does not shrink the file; stop Docker or WSL, then compact it.")).into();
                put(&mut cats, "info", r);
            } else if matches!(ext.as_str(), "exe" | "msi" | "msix" | "msixbundle" | "appx" | "iso" | "dmg" | "pkg")
                && b.stamp < now - 30 * DAY
                && downloads.is_some_and(|d| self.is_under(b.dir, d))
            {
                let mut r = self.big_row(b, g);
                if r.prot < LOCKED {
                    r.prot = CAUTION;
                    r.why.clear();
                    put(&mut cats, "installers", r);
                }
            }
        }
        if cfg!(windows) {
            for name in ["Windows.old", "$Windows.~BT", "$Windows.~WS", "$SysReset", "$GetCurrent"] {
                if let Some(i) = self.find(&format!("{root}{SEP}{name}")) {
                    let n = &self.nodes[i as usize];
                    if n.flags & F_DELETED == 0 && n.size >= 50 * MB {
                        let mut r = self.dir_row(i, g);
                        r.prot = LOCKED;
                        r.expandable = false;
                        r.why = t(tr!("Previous Windows version or upgrade files. Remove them in Settings → System → Storage → Cleanup recommendations.")).into();
                        put(&mut cats, "info", r);
                    }
                }
            }
        }

        let mut groups: Vec<Group> = cats
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(id, mut items)| {
                items.sort_unstable_by_key(|x| std::cmp::Reverse(x.size));
                let (title, desc, risk, aged) = cat_meta(id);
                Group {
                    id: id.to_string(),
                    title: t(title).to_string(),
                    desc: t(desc).to_string(),
                    risk,
                    aged,
                    total: items.iter().map(|r| r.size).sum(),
                    items,
                }
            })
            .collect();
        groups.sort_by(|a, b| (a.risk == LOCKED).cmp(&(b.risk == LOCKED)).then(b.total.cmp(&a.total)));
        groups
    }

    /// Folders and large files in which nothing has changed for `days` days.
    pub fn stale(&self, g: &Guard, min: u64, days: i64, appdata: bool) -> Vec<Row> {
        let cutoff = now_unix() - days * DAY;
        let root = self.root.trim_end_matches(SEP);
        let ad = g.appdata();
        let mut paths: Vec<String> = g.system_roots();
        paths.extend(g.temp_dirs().into_iter().map(|d| d.0));
        for n in ["$recycle.bin", "system volume information", ".trashes"] {
            paths.push(format!("{root}{SEP}{n}"));
        }
        paths.push(format!("{}{SEP}.trash", g.home));
        if !appdata {
            paths.push(ad);
        } else if cfg!(windows) {
            for rel in ["local\\microsoft", "local\\packages", "local\\programs", "roaming\\microsoft"] {
                paths.push(format!("{ad}\\{rel}"));
            }
        }
        let skip: HashSet<u32> = paths.iter().filter(|p| p.len() > 3).filter_map(|p| self.find(p)).collect();

        let mut emitted: HashSet<u32> = HashSet::new();
        let mut out: Vec<Row> = Vec::new();
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i as usize];
            if n.flags & (F_DELETED | F_REPARSE) != 0 || skip.contains(&i) || self.fsize(i) < min {
                continue;
            }
            if i != 0 {
                if self.name(i).eq_ignore_ascii_case(".git") {
                    continue;
                }
                let st = self.stamp(n);
                if n.files > 0 && st > 0 && st < cutoff {
                    let mut r = self.dir_row(i, g);
                    if r.prot < LOCKED {
                        if n.flags & F_GIT != 0 {
                            r.tag = t(tr!("Git project")).into();
                        }
                        out.push(r);
                        emitted.insert(i);
                        continue;
                    }
                }
            }
            stack.extend(self.kids(i));
        }
        for b in &self.big {
            if b.deleted || b.size < min || b.stamp == 0 || b.stamp >= cutoff {
                continue;
            }
            let mut a = b.dir;
            let covered = loop {
                if emitted.contains(&a) || skip.contains(&a) || self.nodes[a as usize].flags & F_DELETED != 0 {
                    break true;
                }
                if a == 0 {
                    break false;
                }
                a = self.nodes[a as usize].parent;
            };
            if !covered {
                let r = self.big_row(b, g);
                if r.prot < LOCKED {
                    out.push(r);
                }
            }
        }
        out.sort_unstable_by_key(|x| std::cmp::Reverse(x.size));
        out.truncate(1000);
        out
    }

    pub fn big_files(&self, g: &Guard, kind: &str, days: i64) -> Vec<Row> {
        let cutoff = if days > 0 { now_unix() - days * DAY } else { i64::MAX };
        let mut out = Vec::new();
        for b in &self.big {
            if b.deleted || b.stamp >= cutoff || (kind != "all" && kind_of(&b.name) != kind) || self.is_gone(b.dir) {
                continue;
            }
            let mut r = self.big_row(b, g);
            if b.hard {
                r.why = t(tr!("This file has a hard link elsewhere: deleting one copy frees no space.")).into();
            }
            out.push(r);
            if out.len() >= 1000 {
                break;
            }
        }
        out
    }

    /// Adds up space per app over the places where apps keep programs and data.
    pub fn apps(&self, g: &Guard) -> Vec<Group> {
        let mut map: HashMap<String, (String, Vec<Row>)> = HashMap::new();
        for (place, label, is_home) in g.app_places() {
            let Some(p) = self.find(&place) else { continue };
            for c in self.kids(p) {
                let n = &self.nodes[c as usize];
                let name = self.name(c);
                if n.flags & (F_DELETED | F_REPARSE) != 0 || n.size < MB || (is_home && !name.starts_with('.')) {
                    continue;
                }
                let key = app_key(name);
                // Dot folders that hold projects or developer toolchains do not count as "apps".
                if is_home
                    && matches!(
                        key.as_str(),
                        "t3" | "claude" | "cargo" | "rustup" | "cache" | "config" | "local" | "trash"
                    )
                {
                    continue;
                }
                if key.is_empty()
                    || key.starts_with("windows")
                    || matches!(
                        key.as_str(),
                        "microsoft"
                            | "packages"
                            | "temp"
                            | "programs"
                            | "commonfiles"
                            | "packagecache"
                            | "cache"
                            | "comms"
                            | "connecteddevicesplatform"
                            | "d3dscache"
                            | "crashdumps"
                            | "publishers"
                            | "peerdistrepub"
                            | "virtualstore"
                            | "applicationdata"
                            | "history"
                            | "internetexplorer"
                            | "modifiablewindowsapps"
                            | "uninstallinformation"
                            | "desktop"
                            | "documents"
                            | "startmenu"
                            | "templates"
                            | "ssh"
                            | "config"
                            | "local"
                            | "regid1991062commicrosoft"
                            | "usoshared"
                            | "usoprivate"
                            | "ssh2"
                            | "placeholdertilelogofolder"
                            | "tempstate"
                            | "utilities"
                    )
                {
                    continue;
                }
                let mut r = self.dir_row(c, g);
                if r.prot >= LOCKED {
                    continue;
                }
                r.tag = label.to_string();
                let title = name.trim_start_matches('.').trim_end_matches(".app").to_string();
                map.entry(key).or_insert_with(|| (title, Vec::new())).1.push(r);
            }
        }
        let mut groups: Vec<Group> = map
            .into_iter()
            .map(|(key, (title, mut items))| {
                items.sort_unstable_by_key(|x| std::cmp::Reverse(x.size));
                let total: u64 = items.iter().map(|r| r.size).sum();
                let desc = items.iter().map(|r| r.tag.as_str()).collect::<Vec<_>>().join(" · ");
                Group { id: key, title, desc, risk: CAUTION, aged: false, total, items }
            })
            .filter(|gr| gr.total >= 100 * MB)
            .collect();
        groups.sort_unstable_by_key(|x| std::cmp::Reverse(x.total));
        groups.truncate(200);
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_folders_of_one_app_share_a_key() {
        assert_eq!(app_key("Some App.app"), "someapp");
        assert_eq!(app_key("com.vendor.SomeApp"), "someapp");
        assert_eq!(app_key(".someapp"), "someapp");
        assert_ne!(app_key("net.sh"), "sh", "two parts are a name, not a bundle id");
    }

    #[test]
    fn file_kinds() {
        for (name, kind) in [
            ("a.MP4", "media"),
            ("setup.exe", "pack"),
            ("ext4.vhdx", "disk"),
            ("x.safetensors", "model"),
            ("notes", "other"),
        ] {
            assert_eq!(kind_of(name), kind, "{name}");
        }
    }

    #[test]
    fn every_category_is_described_and_no_cache_is_locked() {
        for k in KNOWN {
            let (title, desc, risk, _) = cat_meta(k.0);
            assert!(!title.is_empty() && !desc.is_empty());
            assert!(risk < LOCKED, "{} falls back to the view-only group", k.0);
            assert!(!k.2.contains('\\') && !k.2.starts_with('/'), "{} is not a relative path with /", k.2);
        }
    }
}
