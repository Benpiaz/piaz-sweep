//! Protection rules: what may never be deleted, and what deserves a second thought.
//!
//! This is the last line of defence. The window hides the checkbox of a locked item, but the delete
//! command asks `check` again for every single path, whatever the window sent.
//!
//! All comparisons use lower-case paths. The shared part is in `rule`; what differs per system is in
//! `sys_rule` (system areas) and `home_rule` (the user's folder).

use crate::i18n::t;
use crate::tr;
use std::path::MAIN_SEPARATOR as SEP;

pub const OK: u8 = 0;
pub const CAUTION: u8 = 1;
pub const LOCKED: u8 = 2;

type Verdict = (u8, &'static str);

/// Anchors for looking up well-known locations.
#[derive(Clone, Copy)]
pub enum Base {
    Home,
    /// Windows: `%LOCALAPPDATA%`.
    Local,
    /// Windows: `%APPDATA%`.
    Roaming,
    /// Windows: the Windows folder.
    Win,
    /// Windows: `ProgramData`.
    ProgramData,
    /// macOS: `~/Library`.
    Library,
}

pub struct Guard {
    pub home: String,
    pub admin: bool,
    local: String,
    roaming: String,
    win: String,
    pd: String,
    pf: String,
    pf86: String,
    lib: String,
    tmp: String,
    users: String,
    anchors: Vec<String>,
}

#[cfg(windows)]
fn env_lc(key: &str) -> String {
    std::env::var(key).unwrap_or_default().trim_end_matches(SEP).to_lowercase()
}

/// The real path (links resolved) in lower case. Empty if it does not exist.
#[cfg(not(windows))]
fn real_lc(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    std::fs::canonicalize(path).map(|p| p.to_string_lossy().trim_end_matches(SEP).to_lowercase()).unwrap_or_default()
}

fn within(p: &str, base: &str) -> bool {
    !base.is_empty() && p.len() > base.len() && p.starts_with(base) && p.as_bytes()[base.len()] == SEP as u8
}

/// A full path without `.` or `..`, in the form the scanner produces. The rules compare text, so a path
/// written any other way (`C:\\Temp\\..\\Windows`, `c:/windows`, `\\\\?\\C:\\Windows`) must not get past them.
fn is_plain(path: &str) -> bool {
    let rooted = if cfg!(windows) {
        let b = path.as_bytes();
        b.len() >= 2
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b.len() == 2 || b[2] == b'\\')
            && !path.contains('/')
    } else {
        path.starts_with('/')
    };
    rooted
        && !path.contains('\0')
        && !path.split(SEP).any(|c| c == "." || c == "..")
        && !path.contains(&format!("{SEP}{SEP}"))
}

fn has_comp(p: &str, names: &[&str]) -> bool {
    p.split(SEP).any(|c| names.contains(&c))
}

/// Folder names that by convention only hold data that can be recreated.
pub fn is_cache_name(name: &str) -> bool {
    matches!(
        name,
        "cache"
            | "caches"
            | "code cache"
            | "gpucache"
            | "cachestorage"
            | "scriptcache"
            | "cacheddata"
            | "cachedextensionvsixs"
            | "dawncache"
            | "dawngraphitecache"
            | "dawnwebgpucache"
            | "grshadercache"
            | "graphitedawncache"
            | "shadercache"
            | "dxcache"
            | "glcache"
            | "d3dscache"
            | "component_crx_cache"
            | "extensions_crx_cache"
            | "crashpad"
            | "crash reports"
            | "crashdumps"
            | "logs"
            | "temp"
            | "tmp"
    ) || name.ends_with("-updater")
}

impl Guard {
    pub fn new(admin: bool) -> Self {
        let mut g = Guard {
            home: String::new(),
            admin,
            local: String::new(),
            roaming: String::new(),
            win: String::new(),
            pd: String::new(),
            pf: String::new(),
            pf86: String::new(),
            lib: String::new(),
            tmp: String::new(),
            users: String::new(),
            anchors: Vec::new(),
        };
        let mut rel: Vec<&str> = vec![".claude"];
        #[cfg(windows)]
        {
            g.home = env_lc("USERPROFILE");
            g.local = env_lc("LOCALAPPDATA");
            g.roaming = env_lc("APPDATA");
            g.win = env_lc("SystemRoot");
            g.pd = env_lc("ProgramData");
            g.pf = env_lc("ProgramW6432");
            if g.pf.is_empty() {
                g.pf = env_lc("ProgramFiles");
            }
            g.pf86 = env_lc("ProgramFiles(x86)");
            g.tmp = format!("{}\\temp", g.local);
            g.anchors.extend([g.win.clone(), g.pf.clone(), g.pf86.clone(), g.pd.clone()]);
            rel.extend([
                "appdata",
                "appdata\\local",
                "appdata\\roaming",
                "appdata\\locallow",
                "appdata\\local\\temp",
                "appdata\\local\\programs",
                "appdata\\local\\microsoft",
                "appdata\\local\\packages",
                "appdata\\roaming\\microsoft",
                "desktop",
                "documents",
                "downloads",
                "pictures",
                "videos",
                "music",
            ]);
        }
        #[cfg(not(windows))]
        {
            g.home = real_lc(&std::env::var("HOME").unwrap_or_default());
            g.lib = format!("{}/library", g.home);
            g.tmp = real_lc(&std::env::var("TMPDIR").unwrap_or_default());
            for sys in ["/system", "/library", "/applications", "/usr", "/bin", "/sbin", "/private", "/opt", "/volumes"]
            {
                g.anchors.push(sys.to_string());
            }
            g.anchors.extend(["/library/caches".to_string(), "/library/logs".to_string(), g.tmp.clone()]);
            rel.extend([
                "library",
                "library/caches",
                "library/logs",
                "library/application support",
                "library/containers",
                "library/group containers",
                "library/preferences",
                "library/developer",
                "library/mobile documents",
                "desktop",
                "documents",
                "downloads",
                "movies",
                "music",
                "pictures",
                "applications",
                ".trash",
            ]);
        }
        g.users = g.home.rsplit_once(SEP).map(|(a, _)| a.to_string()).unwrap_or_default();
        g.anchors.extend([g.users.clone(), g.home.clone()]);
        for r in rel {
            g.anchors.push(format!("{}{SEP}{r}", g.home));
        }
        for d in crate::os::drives() {
            g.anchors.push(d.root.trim_end_matches(SEP).to_lowercase());
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                g.anchors.push(dir.to_string_lossy().trim_end_matches(SEP).to_lowercase());
            }
        }
        g.anchors.retain(|a| a.len() > 2);
        g.anchors.sort();
        g.anchors.dedup();
        g
    }

    /// Lower-case path of an anchor; empty if this system does not have it.
    pub fn base(&self, b: Base) -> &str {
        match b {
            Base::Home => &self.home,
            Base::Local => &self.local,
            Base::Roaming => &self.roaming,
            Base::Win => &self.win,
            Base::ProgramData => &self.pd,
            Base::Library => &self.lib,
        }
    }

    /// Temporary folders of the user and of the system: (path, belongs to the user).
    pub fn temp_dirs(&self) -> Vec<(String, bool)> {
        let mut v = vec![(self.tmp.clone(), true)];
        if cfg!(windows) {
            v.push((format!("{}\\temp", self.win), false));
        } else {
            v.push(("/private/tmp".to_string(), false));
        }
        v.retain(|d| d.0.len() > 3);
        v
    }

    /// System areas: the pattern search (node_modules, build…) stays out of these.
    pub fn system_roots(&self) -> Vec<String> {
        let v: Vec<String> = if cfg!(windows) {
            vec![self.win.clone(), self.pf.clone(), self.pf86.clone(), self.pd.clone()]
        } else {
            ["/system", "/library", "/applications", "/usr", "/bin", "/sbin", "/private", "/opt"]
                .map(String::from)
                .to_vec()
        };
        v.into_iter().filter(|s| !s.is_empty()).collect()
    }

    /// Folder inside the home directory that holds the data of all apps (`AppData` or `Library`).
    pub fn appdata(&self) -> String {
        format!("{}{SEP}{}", self.home, if cfg!(windows) { "appdata" } else { "library" })
    }

    /// Where apps keep programs and data: (path, label, is the home directory).
    pub fn app_places(&self) -> Vec<(String, &'static str, bool)> {
        let h = &self.home;
        let mut v: Vec<(String, &'static str, bool)> = if cfg!(windows) {
            vec![
                (self.pf.clone(), "Program Files", false),
                (self.pf86.clone(), "Program Files (x86)", false),
                (self.pd.clone(), "ProgramData", false),
                (self.local.clone(), "AppData\\Local", false),
                (format!("{}\\programs", self.local), "AppData\\Local\\Programs", false),
                (self.roaming.clone(), "AppData\\Roaming", false),
                (format!("{h}\\appdata\\locallow"), "AppData\\LocalLow", false),
            ]
        } else {
            vec![
                ("/applications".to_string(), "Applications", false),
                (format!("{h}/applications"), t(tr!("Applications (yours)")), false),
                (format!("{h}/library/application support"), "Application Support", false),
                (format!("{h}/library/containers"), "Containers", false),
                (format!("{h}/library/caches"), "Caches", false),
            ]
        };
        v.push((h.clone(), t(tr!("Home folder")), true));
        v.retain(|p| p.0.len() > 3);
        v
    }

    /// Protection level of a path, and the reason in the current language.
    pub fn check(&self, path: &str) -> Verdict {
        let (level, why) = self.rule(path);
        (level, if why.is_empty() { why } else { t(why) })
    }

    fn rule(&self, path: &str) -> Verdict {
        if !is_plain(path) {
            return (LOCKED, tr!("Not a plain full path"));
        }
        let p = path.trim_end_matches(SEP).to_lowercase();
        // macOS: /var, /tmp and /etc are links into /private; use the real form so the rules match.
        #[cfg(not(windows))]
        let p = match ["/var", "/tmp", "/etc"].iter().find(|a| p == **a || within(&p, a)) {
            Some(_) if std::path::Path::new("/private/var").is_dir() => format!("/private{p}"),
            _ => p,
        };
        // Root of a drive: "c:" on Windows, an empty string (from "/") on macOS.
        if (cfg!(windows) && p.len() <= 2) || p.is_empty() {
            return (LOCKED, tr!("Root of a drive"));
        }
        for a in &self.anchors {
            if *a == p || within(a, &p) {
                return (LOCKED, tr!("Important top-level folder, pick something inside it instead"));
            }
        }
        if let Some(v) = self.sys_rule(&p) {
            return v;
        }
        if has_comp(&p, &[".ssh", ".gnupg", ".aws", ".kube"]) {
            return (LOCKED, tr!("Keys and sign-in data"));
        }
        if has_comp(&p, &[".git"]) {
            return (CAUTION, tr!("Git history of a project"));
        }
        if within(&p, &self.home) {
            if within(&p, &self.tmp) {
                return (OK, "");
            }
            if within(&p, &format!("{}{SEP}.claude", self.home)) {
                return (CAUTION, tr!("Claude data: chat history, settings, skills"));
            }
            if let Some(v) = self.home_rule(&p) {
                return v;
            }
            if p[self.home.len() + 1..].starts_with('.') {
                return (CAUTION, tr!("Tool folder: may hold settings, sign-ins or projects"));
            }
        } else if within(&p, &self.users) {
            return (CAUTION, tr!("Belongs to another account on this computer"));
        }
        (OK, "")
    }

    #[cfg(windows)]
    fn sys_rule(&self, p: &str) -> Option<Verdict> {
        let first = p.get(3..).unwrap_or("").split('\\').next().unwrap_or("");
        if matches!(
            first,
            "pagefile.sys"
                | "hiberfil.sys"
                | "swapfile.sys"
                | "dumpstack.log"
                | "dumpstack.log.tmp"
                | "system volume information"
                | "$recycle.bin"
                | "recovery"
                | "boot"
                | "efi"
                | "bootmgr"
                | "bootnxt"
                | "documents and settings"
                | "$winreagent"
                | "$extend"
                | "config.msi"
                | "$sysreset"
                | "$getcurrent"
                | "$windows.~bt"
                | "$windows.~ws"
                | "windows.old"
        ) {
            return Some((LOCKED, tr!("Windows system file")));
        }
        if within(p, &self.win) {
            let rel = &p[self.win.len() + 1..];
            const ALLOWED: [&str; 6] = [
                "temp\\",
                "softwaredistribution\\download\\",
                "logs\\",
                "minidump\\",
                "livekernelreports\\",
                "serviceprofiles\\networkservice\\appdata\\local\\microsoft\\windows\\deliveryoptimization\\cache\\",
            ];
            if rel == "memory.dmp" || ALLOWED.iter().any(|a| rel.starts_with(a)) {
                return Some((CAUTION, tr!("Temporary system file, needs administrator rights to delete")));
            }
            return Some((LOCKED, tr!("Windows folder")));
        }
        for base in [&self.pf, &self.pf86] {
            if within(p, base) {
                let top = p[base.len() + 1..].split('\\').next().unwrap_or("");
                if top.starts_with("windows") || matches!(top, "common files" | "modifiablewindowsapps" | "microsoft") {
                    return Some((LOCKED, tr!("Part of Windows")));
                }
                return Some((CAUTION, tr!("Installed app, better uninstalled in Settings → Apps")));
            }
        }
        if within(p, &self.pd) {
            let rel = &p[self.pd.len() + 1..];
            if rel.starts_with("microsoft\\windows\\wer\\") {
                return Some((CAUTION, tr!("Windows error reports, need administrator rights to delete")));
            }
            if rel == "microsoft" || rel.starts_with("microsoft\\") {
                return Some((LOCKED, tr!("Windows system data")));
            }
            return Some((CAUTION, tr!("Data shared by apps")));
        }
        None
    }

    #[cfg(windows)]
    fn home_rule(&self, p: &str) -> Option<Verdict> {
        if within(p, &format!("{}\\claude", self.roaming)) {
            return Some((CAUTION, tr!("Claude data: chat history, settings, skills")));
        }
        for rel in ["appdata\\local\\microsoft", "appdata\\roaming\\microsoft", "appdata\\local\\packages"] {
            if within(p, &format!("{}\\{rel}", self.home)) {
                return Some((CAUTION, tr!("Data of Windows and Microsoft apps")));
            }
        }
        let appdata = self.appdata();
        if within(p, &appdata) {
            if p[appdata.len() + 1..].split('\\').any(is_cache_name) {
                return Some((OK, ""));
            }
            return Some((CAUTION, tr!("App data: deleting it may lose settings or sign-ins")));
        }
        None
    }

    #[cfg(not(windows))]
    fn sys_rule(&self, p: &str) -> Option<Verdict> {
        if within(p, &self.tmp) || within(p, "/private/tmp") {
            return Some((OK, ""));
        }
        if within(p, "/library/caches") || within(p, "/library/logs") {
            return Some((CAUTION, tr!("Shared caches and logs, need administrator rights to delete")));
        }
        if within(p, "/library") {
            return Some((CAUTION, tr!("Data shared by apps")));
        }
        if within(p, "/applications") {
            return Some((CAUTION, tr!("Installed app: deleting it here uninstalls it, its data stays in Library")));
        }
        if within(p, "/opt") {
            return Some((CAUTION, tr!("Software installed by Homebrew or another tool")));
        }
        for sys in ["/system", "/usr", "/bin", "/sbin", "/private", "/etc", "/var", "/dev", "/cores"] {
            if within(p, sys) {
                return Some((LOCKED, tr!("System folder")));
            }
        }
        None
    }

    #[cfg(not(windows))]
    fn home_rule(&self, p: &str) -> Option<Verdict> {
        if within(p, &format!("{}/.trash", self.home)) {
            return Some((OK, ""));
        }
        if within(p, &format!("{}/mobile documents", self.lib)) {
            return Some((CAUTION, tr!("iCloud Drive documents: deleting them here deletes them on every device")));
        }
        if within(p, &self.lib) {
            let rel = &p[self.lib.len() + 1..];
            if rel.starts_with("caches/") || rel.starts_with("logs/") || rel.split('/').any(is_cache_name) {
                return Some((OK, ""));
            }
            return Some((CAUTION, tr!("App data: deleting it may lose settings or sign-ins")));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(g: &Guard, level: u8, paths: &[String]) {
        for p in paths {
            assert_eq!(g.check(p).0, level, "{p}: {}", g.check(p).1);
        }
    }

    #[test]
    fn home_and_its_main_folders_are_locked() {
        let g = Guard::new(false);
        let home = &g.home;
        assert!(!home.is_empty());
        levels(
            &g,
            LOCKED,
            &[
                home.clone(),
                home.to_uppercase(),
                format!("{home}{SEP}"),
                format!("{home}{SEP}Documents"),
                format!("{home}{SEP}Downloads"),
                format!("{home}{SEP}.ssh{SEP}id_ed25519"),
                format!("{home}{SEP}projects{SEP}.aws"),
                g.users.clone(),
            ],
        );
        levels(
            &g,
            OK,
            &[format!("{home}{SEP}Downloads{SEP}old.zip"), format!("{home}{SEP}projects{SEP}app{SEP}target")],
        );
        levels(
            &g,
            CAUTION,
            &[format!("{home}{SEP}projects{SEP}app{SEP}.git"), format!("{home}{SEP}.claude{SEP}skills")],
        );
    }

    #[test]
    fn paths_that_are_not_plain_are_locked() {
        let g = Guard::new(false);
        let home = g.home.clone();
        let mut odd = vec![
            String::new(),
            "relative".into(),
            format!("{home}{SEP}Downloads{SEP}..{SEP}Documents"),
            format!("{home}{SEP}.{SEP}Downloads{SEP}x"),
            format!("{home}{SEP}{SEP}Downloads{SEP}x"),
        ];
        if cfg!(windows) {
            odd.extend([r"\\?\C:\Windows", r"\\server\share\x", "c:/temp/x", r"C:temp"].map(String::from));
        }
        levels(&g, LOCKED, &odd);
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_areas() {
        let g = Guard::new(false);
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        levels(
            &g,
            LOCKED,
            &own(&[
                r"C:\",
                "C:",
                r"C:\Windows",
                r"c:\WINDOWS\System32\drivers",
                r"C:\Windows\WinSxS",
                r"C:\Windows\Temp",
                r"C:\Program Files",
                r"C:\Program Files\Common Files\x",
                r"C:\Program Files\WindowsApps\x",
                r"C:\ProgramData\Microsoft\Crypto",
                r"C:\pagefile.sys",
                r"C:\hiberfil.sys",
                r"C:\$Recycle.Bin\S-1-5-21",
                r"C:\System Volume Information",
                r"D:\System Volume Information\x",
                r"C:\Windows.old",
                r"C:\Users",
            ]),
        );
        levels(
            &g,
            CAUTION,
            &own(&[
                r"C:\Windows\Temp\x.tmp",
                r"C:\Program Files\SomeApp",
                r"C:\ProgramData\SomeApp",
                r"C:\Users\Someone Else\x",
            ]),
        );
        let local = g.base(Base::Local);
        levels(&g, OK, &[format!(r"{local}\Temp\x"), format!(r"{local}\SomeApp\Cache"), r"C:\work\video.mp4".into()]);
        levels(&g, CAUTION, &[format!(r"{local}\SomeApp"), format!(r"{local}\SomeApp\settings.json")]);
        levels(&g, LOCKED, &[format!(r"{local}\Temp"), local.to_string()]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_system_areas() {
        let g = Guard::new(false);
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        levels(
            &g,
            LOCKED,
            &own(&[
                "/",
                "/System",
                "/System/Library/CoreServices",
                "/usr/bin",
                "/bin/sh",
                "/private/var/db",
                "/var/db",
                "/etc/hosts",
                "/Library",
                "/Applications",
                "/Users",
                "/Volumes",
                "/opt",
            ]),
        );
        levels(&g, CAUTION, &own(&["/Library/Caches/x", "/Applications/Some.app", "/opt/homebrew"]));
        levels(&g, OK, &own(&["/private/tmp/x", "/tmp/x"]));
        let lib = g.base(Base::Library);
        levels(&g, LOCKED, &[lib.to_string(), format!("{lib}/Caches"), format!("{lib}/Mobile Documents")]);
        levels(&g, OK, &[format!("{lib}/Caches/com.some.app")]);
        levels(&g, CAUTION, &[format!("{lib}/Application Support/Some App"), format!("{lib}/Mobile Documents/x")]);
    }
}
