//! Scans a drive in parallel and builds the directory tree in memory.
//!
//! Everything platform independent lives here. Reading a single directory lives in `windows.rs`
//! and `unix.rs`. A file with several hard links is counted once, so the numbers match the space
//! you actually get back.

use crate::i18n::{t, tf};
use crate::tr;
use std::path::MAIN_SEPARATOR as SEP;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(not(windows))]
#[path = "unix.rs"]
mod imp;

pub use imp::{list_files, normalize_root};

pub const NONE: u32 = u32::MAX;

pub const F_REPARSE: u16 = 1; // junction or symlink: never entered
pub const F_DENIED: u16 = 2; // could not be read
pub const F_CACHEDIR: u16 = 4; // contains CACHEDIR.TAG
pub const F_RUSTC: u16 = 8; // contains .rustc_info.json
pub const F_PYVENV: u16 = 16; // contains pyvenv.cfg
pub const F_PKGJSON: u16 = 32; // contains package.json
pub const F_GIT: u16 = 64; // contains .git
pub const F_DELETED: u16 = 128; // deleted during this session
pub const F_PARTIAL: u16 = 256; // only partly deleted

/// Files of at least this size are kept individually for the "largest files" list.
pub const BIG_MIN: u64 = 16 << 20;

/// One directory in the tree. Kept small (56 bytes) because a full drive has a million of them.
/// Names share one big string; hard link figures sit in a side table because they are rarely non-zero.
#[derive(Clone, Copy)]
pub struct DirNode {
    pub parent: u32,
    pub child_start: u32,
    pub child_count: u32,
    name_off: u32,
    name_len: u16,
    pub flags: u16,
    pub own_files: u32,
    /// Number of files and subdirectories, summed over the whole subtree.
    pub files: u32,
    pub dirs: u32,
    /// Last change (Unix seconds): of the whole subtree, of the files directly inside, of the directory itself.
    pub newest: u32,
    pub own_newest: u32,
    pub dir_stamp: u32,
    /// Bytes on disk, summed over the whole subtree.
    pub size: u64,
}

impl DirNode {
    fn new(parent: u32, name_off: u32, name_len: u16, flags: u16, dir_stamp: u32) -> Self {
        DirNode {
            parent,
            child_start: 0,
            child_count: 0,
            name_off,
            name_len,
            flags,
            own_files: 0,
            files: 0,
            dirs: 0,
            newest: 0,
            own_newest: 0,
            dir_stamp,
            size: 0,
        }
    }
}

pub struct BigFile {
    pub name: Box<str>,
    pub dir: u32,
    pub size: u64,
    pub stamp: i64,
    /// File id assigned by the OS, only used while scanning.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) key: u64,
    pub hard: bool,
    pub deleted: bool,
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub cancel: AtomicBool,
    pub want_path: AtomicBool,
    pub current: Mutex<String>,
}

pub struct Scan {
    pub root: String,
    pub is_drive: bool,
    pub nodes: Vec<DirNode>,
    names: String,
    pub big: Vec<BigFile>,
    /// (directory, bytes already counted elsewhere, bytes also linked from outside), sorted by directory.
    links: Vec<(u32, u64, u64)>,
    pub denied: u64,
    pub elapsed_ms: u64,
}

pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn clamp_stamp(secs: i64) -> u32 {
    secs.clamp(0, u32::MAX as i64) as u32
}

/// Last change of an entry: modified or created, whichever is newer. Dates in the future (a wrong
/// clock) are ignored, otherwise the directory would look "new" forever.
pub(crate) fn pick_stamp(write: i64, create: i64, now: i64) -> i64 {
    let lim = now + 86_400;
    let w = if write > lim { 0 } else { write };
    let c = if create > lim { 0 } else { create };
    w.max(c).max(0)
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with(SEP) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{SEP}{name}")
    }
}

fn build_path(nodes: &[DirNode], names: &str, root: &str, mut i: u32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    while i != 0 {
        let n = &nodes[i as usize];
        parts.push(&names[n.name_off as usize..n.name_off as usize + n.name_len as usize]);
        i = n.parent;
    }
    let mut s = String::with_capacity(root.len() + parts.iter().map(|p| p.len() + 1).sum::<usize>());
    s.push_str(root);
    for p in parts.iter().rev() {
        if !s.ends_with(SEP) {
            s.push(SEP);
        }
        s.push_str(p);
    }
    s
}

/// Compares a file name with a lower-case literal, ignoring ASCII case.
pub(crate) fn eq_ci<T: Copy + Into<u32>>(name: &[T], lit: &str) -> bool {
    name.len() == lit.len()
        && name.iter().zip(lit.bytes()).all(|(&c, l)| {
            let c: u32 = c.into();
            let c = if (65..=90).contains(&c) { c + 32 } else { c };
            c == l as u32
        })
}

/// Marks the kind of directory, derived from the name of a file inside it.
pub(crate) fn marker<T: Copy + Into<u32>>(n: &[T]) -> u16 {
    match n.len() {
        12 if eq_ci(n, "cachedir.tag") => F_CACHEDIR,
        12 if eq_ci(n, "package.json") => F_PKGJSON,
        16 if eq_ci(n, ".rustc_info.json") => F_RUSTC,
        10 if eq_ci(n, "pyvenv.cfg") => F_PYVENV,
        4 if eq_ci(n, ".git") => F_GIT,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------------------------
// State shared by all workers during a scan.

pub(crate) trait NameSrc {
    fn push_to(&self, out: &mut String);
}

pub(crate) struct Sub<N> {
    pub name: N,
    pub flags: u16,
    pub stamp: u32,
}

/// Totals for the files directly inside one directory.
#[derive(Default)]
pub(crate) struct Own {
    pub files: u32,
    pub size: u64,
    pub newest: i64,
    pub flags: u16,
}

/// A file seen again through a hard link: `a` is the directory of the first sighting, `b` of this one.
pub(crate) struct LinkEv {
    pub a: u32,
    pub b: u32,
    pub linked: u64,
    pub shared: u64,
}

struct Arena {
    nodes: Vec<DirNode>,
    names: String,
}

pub(crate) struct Ctx {
    arena: Mutex<Arena>,
    pub big: Mutex<Vec<BigFile>>,
    links: Mutex<Vec<LinkEv>>,
    pub prog: Arc<Progress>,
    pub now: i64,
    root: String,
}

impl Ctx {
    /// Stores the result of reading one directory. Returns the index of its first subdirectory.
    pub(crate) fn commit<N: NameSrc>(
        &self,
        idx: u32,
        subs: &[Sub<N>],
        own: Own,
        bigs: &mut Vec<BigFile>,
        evs: &mut Vec<LinkEv>,
    ) -> u32 {
        let pg = &*self.prog;
        if own.flags & F_DENIED != 0 {
            pg.denied.fetch_add(1, Relaxed);
        }
        pg.files.fetch_add(own.files as u64, Relaxed);
        pg.dirs.fetch_add(1, Relaxed);
        pg.bytes.fetch_add(own.size, Relaxed);
        let newest = clamp_stamp(own.newest);
        let start = {
            let mut guard = self.arena.lock().unwrap();
            let a = &mut *guard;
            let start = a.nodes.len() as u32;
            a.nodes.reserve(subs.len());
            for s in subs {
                let off = a.names.len();
                s.name.push_to(&mut a.names);
                let len = (a.names.len() - off).min(u16::MAX as usize) as u16;
                a.nodes.push(DirNode::new(idx, off as u32, len, s.flags, s.stamp));
            }
            let n = &mut a.nodes[idx as usize];
            n.child_start = start;
            n.child_count = subs.len() as u32;
            n.own_files = own.files;
            n.files = own.files;
            n.size = own.size;
            n.own_newest = newest;
            n.newest = newest;
            n.flags |= own.flags;
            start
        };
        if !bigs.is_empty() {
            self.big.lock().unwrap().append(bigs);
        }
        if !evs.is_empty() {
            self.links.lock().unwrap().append(evs);
        }
        start
    }

    /// A directory that could not be opened.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn mark_denied(&self, idx: u32) {
        self.prog.denied.fetch_add(1, Relaxed);
        self.prog.dirs.fetch_add(1, Relaxed);
        self.arena.lock().unwrap().nodes[idx as usize].flags |= F_DENIED;
    }

    /// Every now and then, reports the path being scanned to the progress display.
    pub(crate) fn sample(&self, idx: u32) {
        if !self.prog.want_path.swap(false, Relaxed) {
            return;
        }
        let path = {
            let a = self.arena.lock().unwrap();
            build_path(&a.nodes, &a.names, &self.root, idx)
        };
        if let Ok(mut cur) = self.prog.current.try_lock() {
            *cur = path;
        }
    }

    fn finish(self, t0: Instant) -> Result<Scan, String> {
        let Ctx { arena, big, links, prog, root, .. } = self;
        let Arena { mut nodes, mut names } = arena.into_inner().unwrap();
        let mut big = big.into_inner().unwrap();
        let events = links.into_inner().unwrap();
        if nodes.len() == 1 && nodes[0].flags & F_DENIED != 0 && nodes[0].own_files == 0 {
            return Err(tf(tr!("Could not open {path}"), &[("path", &root)]));
        }
        nodes.shrink_to_fit();
        names.shrink_to_fit();

        // Children always have a higher index than their parent, so walking backwards sums leaves into the root.
        let n = nodes.len();
        for i in (1..n).rev() {
            let c = nodes[i];
            let p = &mut nodes[c.parent as usize];
            p.size += c.size;
            p.files = p.files.saturating_add(c.files);
            p.dirs = p.dirs.saturating_add(c.dirs + 1);
            p.newest = p.newest.max(c.newest);
        }

        // Hard links: record the shared bytes on every level below the common ancestor of both places.
        let mut links: Vec<(u32, u64, u64)> = Vec::new();
        if !events.is_empty() {
            let mut depth = vec![0u16; n];
            for i in 1..n {
                depth[i] = depth[nodes[i].parent as usize].saturating_add(1);
            }
            let mut linked = vec![0u64; n];
            let mut shared = vec![0u64; n];
            for ev in &events {
                let (mut x, mut y) = (ev.a as usize, ev.b as usize);
                while depth[x] > depth[y] {
                    shared[x] += ev.shared;
                    x = nodes[x].parent as usize;
                }
                while depth[y] > depth[x] {
                    linked[y] += ev.linked;
                    y = nodes[y].parent as usize;
                }
                while x != y {
                    shared[x] += ev.shared;
                    linked[y] += ev.linked;
                    x = nodes[x].parent as usize;
                    y = nodes[y].parent as usize;
                }
            }
            links = (0..n).filter(|&i| linked[i] | shared[i] != 0).map(|i| (i as u32, linked[i], shared[i])).collect();
        }

        big.sort_unstable_by_key(|b| std::cmp::Reverse(b.size));
        big.shrink_to_fit();
        Ok(Scan {
            is_drive: crate::os::is_volume_root(&root),
            root,
            nodes,
            names,
            big,
            links,
            denied: prog.denied.load(Relaxed),
            elapsed_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

pub fn run(root: &str, prog: Arc<Progress>) -> Result<Scan, String> {
    let t0 = Instant::now();
    let root = normalize_root(root)?;
    let threads = std::env::var("PIAZ_SWEEP_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8))
        .clamp(1, 64);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("scan-{i}"))
        .build()
        .map_err(|e| e.to_string())?;

    let cx = Ctx {
        arena: Mutex::new(Arena { nodes: Vec::with_capacity(1 << 16), names: String::with_capacity(1 << 20) }),
        big: Mutex::new(Vec::new()),
        links: Mutex::new(Vec::new()),
        prog: prog.clone(),
        now: now_unix(),
        root: root.clone(),
    };
    cx.arena.lock().unwrap().nodes.push(DirNode::new(NONE, 0, 0, 0, 0));
    imp::walk(&cx, &root, &pool);
    drop(pool);

    if prog.cancel.load(Relaxed) {
        return Err(t(tr!("Scan cancelled")).into());
    }
    cx.finish(t0)
}

impl Scan {
    pub fn kids(&self, i: u32) -> std::ops::Range<u32> {
        let n = &self.nodes[i as usize];
        n.child_start..n.child_start + n.child_count
    }

    pub fn name(&self, i: u32) -> &str {
        let n = &self.nodes[i as usize];
        &self.names[n.name_off as usize..n.name_off as usize + n.name_len as usize]
    }

    fn link(&self, i: u32) -> (u64, u64) {
        match self.links.binary_search_by_key(&i, |l| l.0) {
            Ok(k) => (self.links[k].1, self.links[k].2),
            Err(_) => (0, 0),
        }
    }

    /// Bytes freed if this directory alone is deleted.
    pub fn fsize(&self, i: u32) -> u64 {
        self.nodes[i as usize].size.saturating_sub(self.link(i).1)
    }

    /// Bytes that also have a hard link elsewhere and are therefore not part of `fsize`.
    pub fn hard(&self, i: u32) -> u64 {
        let (linked, shared) = self.link(i);
        linked + shared
    }

    pub fn stamp(&self, n: &DirNode) -> i64 {
        (if n.newest > 0 { n.newest } else { n.dir_stamp }) as i64
    }

    pub fn path_of(&self, i: u32) -> String {
        build_path(&self.nodes, &self.names, &self.root, i)
    }

    /// Finds a directory by path, ignoring case.
    pub fn find(&self, path: &str) -> Option<u32> {
        if path.is_empty() {
            return None;
        }
        #[cfg(windows)]
        let path = path.replace('/', "\\");
        let p = path.trim_end_matches(SEP);
        let root = self.root.trim_end_matches(SEP);
        if p.len() < root.len() || !p.is_char_boundary(root.len()) {
            return None;
        }
        let (head, rest) = p.split_at(root.len());
        if head.to_lowercase() != root.to_lowercase() || !(rest.is_empty() || rest.starts_with(SEP)) {
            return None;
        }
        let mut cur = 0u32;
        for comp in rest.split(SEP).filter(|c| !c.is_empty()) {
            let mut found = self.kids(cur).find(|&c| self.name(c).eq_ignore_ascii_case(comp));
            if found.is_none() {
                let lc = comp.to_lowercase();
                found = self.kids(cur).find(|&c| self.name(c).to_lowercase() == lc);
            }
            cur = found?;
            if self.nodes[cur as usize].flags & F_DELETED != 0 {
                return None;
            }
        }
        Some(cur)
    }

    pub fn is_under(&self, mut i: u32, anc: u32) -> bool {
        loop {
            if i == anc {
                return true;
            }
            if i == 0 || i == NONE {
                return false;
            }
            i = self.nodes[i as usize].parent;
        }
    }

    /// Deleted during this session, directly or through an ancestor.
    pub fn is_gone(&self, mut i: u32) -> bool {
        loop {
            let n = &self.nodes[i as usize];
            if n.flags & F_DELETED != 0 {
                return true;
            }
            if n.parent == NONE {
                return false;
            }
            i = n.parent;
        }
    }

    fn shrink_ancestors(&mut self, from: u32, size: u64, files: u32, dirs: u32) {
        let mut p = from;
        while p != NONE {
            let n = &mut self.nodes[p as usize];
            n.size = n.size.saturating_sub(size);
            n.files = n.files.saturating_sub(files);
            n.dirs = n.dirs.saturating_sub(dirs);
            p = n.parent;
        }
    }

    fn drop_dir(&mut self, i: u32) {
        let (size, files, dirs, parent) = {
            let n = &mut self.nodes[i as usize];
            n.flags |= F_DELETED;
            (n.size, n.files, n.dirs + 1, n.parent)
        };
        self.shrink_ancestors(parent, size, files, dirs);
    }

    fn drop_file(&mut self, dir: u32, name: &str, size: u64) {
        let mut sz = size;
        if let Some(b) = self.big.iter_mut().find(|b| b.dir == dir && !b.deleted && &*b.name == name) {
            b.deleted = true;
            sz = b.size;
        }
        let n = &mut self.nodes[dir as usize];
        n.own_files = n.own_files.saturating_sub(1);
        self.shrink_ancestors(dir, sz, 1, 0);
    }

    /// Updates the tree after a path has been deleted for good.
    pub fn forget(&mut self, path: &str, size: u64) {
        if let Some(i) = self.find(path) {
            if i != 0 {
                self.drop_dir(i);
            }
            return;
        }
        if let Some(pos) = path.rfind(SEP) {
            let (dir, name) = (&path[..pos], &path[pos + 1..]);
            // "C:" or "" is a root: give it its trailing separator back.
            let dir = if dir.len() <= 2 { format!("{dir}{SEP}") } else { dir.to_string() };
            if let Some(d) = self.find(&dir) {
                self.drop_file(d, name, size);
            }
        }
    }

    /// A partly deleted directory: store what is left and hide the outdated subtree.
    pub fn mark_partial(&mut self, path: &str, remaining: u64, remaining_files: u64) {
        let Some(i) = self.find(path) else { return };
        if i == 0 {
            return;
        }
        let left = remaining_files.min(u32::MAX as u64) as u32;
        let (old_size, old_files, old_dirs, parent) = {
            let n = &self.nodes[i as usize];
            (n.size, n.files, n.dirs, n.parent)
        };
        for c in self.kids(i) {
            self.nodes[c as usize].flags |= F_DELETED;
        }
        let n = &mut self.nodes[i as usize];
        n.flags |= F_PARTIAL;
        n.child_count = 0;
        n.size = remaining;
        n.files = left;
        n.own_files = left;
        n.dirs = 0;
        if let Ok(k) = self.links.binary_search_by_key(&i, |l| l.0) {
            self.links[k] = (i, 0, 0);
        }
        self.shrink_ancestors(parent, old_size.saturating_sub(remaining), old_files.saturating_sub(left), old_dirs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_in_the_future_are_ignored() {
        let now = 1_700_000_000;
        assert_eq!(pick_stamp(now - 10, now - 20, now), now - 10);
        assert_eq!(pick_stamp(now + 10 * 86_400, now - 20, now), now - 20);
        assert_eq!(pick_stamp(-5, 0, now), 0);
    }

    #[test]
    fn markers_ignore_case() {
        assert_eq!(marker(b"CACHEDIR.TAG"), F_CACHEDIR);
        assert_eq!(marker(b"package.json"), F_PKGJSON);
        assert_eq!(marker(b"packages.json"), 0);
    }

    #[test]
    fn a_tree_node_stays_small() {
        // A full drive has about a million of these.
        assert_eq!(std::mem::size_of::<DirNode>(), 56);
    }

    #[cfg(windows)]
    #[test]
    fn roots_are_normalised() {
        assert_eq!(normalize_root("c:").unwrap(), "C:\\");
        assert_eq!(normalize_root(" \"c:/windows/\" ").unwrap().to_lowercase(), "c:\\windows");
        assert!(normalize_root("windows").is_err());
        assert!(normalize_root(r"\\server\share").is_err());
        // A short name must not hide the real folder from the protection rules.
        assert!(!normalize_root(r"C:\PROGRA~1").unwrap().contains('~'));
    }
}
