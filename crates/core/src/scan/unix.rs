//! Reads directories on macOS and Linux using the standard library.
//!
//! `read_dir` reports the entry type without an extra system call; each file needs exactly one
//! `fstatat`. Sizes are the blocks really used on disk. Files with several hard links are recognised
//! by their link count, so only those have to go through the lookup table.

use super::*;
use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

impl NameSrc for OsString {
    fn push_to(&self, out: &mut String) {
        out.push_str(&self.to_string_lossy());
    }
}

pub fn normalize_root(input: &str) -> Result<String, String> {
    let s = input.trim().trim_matches('"');
    let s = match s.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", std::env::var("HOME").unwrap_or_default()),
        None => s.to_string(),
    };
    if !s.starts_with('/') {
        return Err(t(tr!("The path has to start with /")).into());
    }
    // Resolve to the real path (/tmp becomes /private/tmp) so it matches the scanned tree.
    let real = std::fs::canonicalize(&s).map_err(|_| tf(tr!("Folder not found: {path}"), &[("path", &s)]))?;
    Ok(real.to_string_lossy().into_owned())
}

fn stamp_of(m: &std::fs::Metadata, now: i64) -> i64 {
    let created =
        m.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
    pick_stamp(m.mtime(), created, now)
}

/// Calls `f(name, bytes on disk, last change)` for every file directly inside `dir`.
pub fn list_files(dir: &str, mut f: impl FnMut(String, u64, i64)) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let now = now_unix();
    for ent in rd.flatten() {
        let Ok(ft) = ent.file_type() else { continue };
        if ft.is_dir() || (ft.is_symlink() && points_to_dir(&ent.path())) {
            continue;
        }
        let Ok(m) = ent.metadata() else { continue };
        f(ent.file_name().to_string_lossy().into_owned(), m.blocks() * 512, stamp_of(&m, now));
    }
}

/// A symlink that points to a directory. Only asked for symlinks, which are rare.
fn points_to_dir(path: &std::path::Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

/// When scanning from `/`: other volumes, virtual file systems, or the same data seen through another
/// path. Entering them would count things twice, or count what is not on this drive.
const SKIP_FROM_ROOT: [&str; 10] =
    ["/Volumes", "/System/Volumes", "/dev", "/proc", "/sys", "/net", "/home", "/Network", "/.vol", "/run"];

struct UnixCtx<'a> {
    base: &'a Ctx,
    /// (device, inode) of files with several hard links: directory of the first sighting, and whether it was seen again.
    multi: Mutex<HashMap<(u64, u64), (u32, bool)>>,
    from_root: bool,
}

fn visit<'s>(s: &rayon::Scope<'s>, cx: &'s UnixCtx<'s>, idx: u32, path: PathBuf, depth: u32) {
    let base = cx.base;
    if base.prog.cancel.load(Relaxed) {
        return;
    }
    base.sample(idx);

    let mut subs: Vec<Sub<OsString>> = Vec::new();
    let mut bigs: Vec<BigFile> = Vec::new();
    let mut evs: Vec<LinkEv> = Vec::new();
    let mut own = Own::default();

    match std::fs::read_dir(&path) {
        Err(_) => own.flags |= F_DENIED,
        Ok(rd) => {
            for ent in rd.flatten() {
                let Ok(ft) = ent.file_type() else { continue };
                let name = ent.file_name();
                if ft.is_dir() {
                    if cx.from_root && depth <= 1 {
                        let full = path.join(&name);
                        if SKIP_FROM_ROOT.iter().any(|p| full.as_os_str() == *p) {
                            continue;
                        }
                    }
                    if eq_ci(name.as_bytes(), ".git") {
                        own.flags |= F_GIT;
                    }
                    let stamp = ent.metadata().map(|m| stamp_of(&m, base.now)).unwrap_or(0);
                    subs.push(Sub { name, flags: 0, stamp: clamp_stamp(stamp) });
                    continue;
                }
                if ft.is_symlink() {
                    // A symlink takes no space worth mentioning and is never followed. One that points to a
                    // directory shows up as a linked directory, anything else counts as a file.
                    if points_to_dir(&path.join(&name)) {
                        let stamp = ent.metadata().map(|m| stamp_of(&m, base.now)).unwrap_or(0);
                        subs.push(Sub { name, flags: F_REPARSE, stamp: clamp_stamp(stamp) });
                    } else {
                        own.files += 1;
                    }
                    continue;
                }
                own.files += 1;
                let Ok(m) = ent.metadata() else { continue };
                own.flags |= marker(name.as_bytes());
                let mut sz = m.blocks() * 512;
                let hard = m.nlink() > 1;
                if hard && sz > 0 {
                    let mut map = cx.multi.lock().unwrap();
                    match map.get_mut(&(m.dev(), m.ino())) {
                        None => {
                            map.insert((m.dev(), m.ino()), (idx, false));
                        }
                        Some(seen) => {
                            if seen.0 != idx {
                                evs.push(LinkEv { a: seen.0, b: idx, linked: sz, shared: if seen.1 { 0 } else { sz } });
                            }
                            seen.1 = true;
                            sz = 0;
                        }
                    }
                }
                let stamp = stamp_of(&m, base.now);
                own.size += sz;
                own.newest = own.newest.max(stamp);
                if sz >= BIG_MIN {
                    bigs.push(BigFile {
                        name: name.to_string_lossy().into_owned().into_boxed_str(),
                        dir: idx,
                        size: sz,
                        stamp,
                        key: m.ino(),
                        hard,
                        deleted: false,
                    });
                }
            }
        }
    }
    let start = base.commit(idx, &subs, own, &mut bigs, &mut evs);
    for (k, sub) in subs.into_iter().enumerate() {
        if sub.flags & F_REPARSE != 0 {
            continue;
        }
        let (child, next) = (start + k as u32, path.join(&sub.name));
        s.spawn(move |s| visit(s, cx, child, next, depth + 1));
    }
}

pub(super) fn walk(base: &Ctx, root: &str, pool: &rayon::ThreadPool) {
    let cx = UnixCtx { base, multi: Mutex::new(HashMap::new()), from_root: root == "/" };
    pool.scope(|s| visit(s, &cx, 0, PathBuf::from(root), 0));
}
