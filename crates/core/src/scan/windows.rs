//! Reads directories on Windows.
//!
//! Every directory is opened relative to its parent (`NtOpenFile` with the parent's handle), so the
//! kernel does not resolve the whole path from the root again. One `GetFileInformationByHandleEx`
//! call returns the real size on disk and the file id for a whole batch of entries.

use super::*;
use crate::ffi::*;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::AtomicU32;
use std::sync::OnceLock;

const REC_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

impl NameSrc for Vec<u16> {
    fn push_to(&self, out: &mut String) {
        out.extend(char::decode_utf16(self.iter().copied()).map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER)));
    }
}

pub fn normalize_root(input: &str) -> Result<String, String> {
    let mut s = input.trim().trim_matches('"').replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if s.len() == 2 && s.as_bytes()[1] == b':' {
        s.push('\\');
    }
    let b = s.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return Err(t(tr!("The path has to look like C:\\ or C:\\folder")).into());
    }
    // Resolve short names (C:\PROGRA~1), junctions and SUBST drives, so the protection rules always
    // see the real location. A path on a network share keeps the form it was typed in.
    if let Ok(real) = std::fs::canonicalize(&s) {
        if let Some(plain) = real.to_string_lossy().strip_prefix(r"\\?\") {
            if plain.as_bytes().get(1) == Some(&b':') {
                s = plain.to_string();
            }
        }
    }
    let mut out = String::with_capacity(s.len());
    out.push(s.as_bytes()[0].to_ascii_uppercase() as char);
    out.push_str(&s[1..]);
    Ok(out)
}

/// Handle of an open directory, closed when nobody uses it any more.
struct DirH(HANDLE);
// SAFETY: Windows kernel handles may be used from any thread.
unsafe impl Send for DirH {}
unsafe impl Sync for DirH {}
impl Drop for DirH {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Opens a full path as `\\?\C:\...`, which lifts the 260 character limit.
fn open_path(path: &str) -> Option<DirH> {
    let mut w: Vec<u16> = Vec::with_capacity(path.len() + 8);
    if !path.starts_with(r"\\") {
        w.extend(r"\\?\".encode_utf16());
    }
    w.extend(path.encode_utf16());
    w.push(0);
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        )
    };
    (h != INVALID_HANDLE_VALUE).then(|| DirH(h))
}

/// Opens a subdirectory by name, relative to its parent's handle.
fn open_rel(parent: &DirH, name: &[u16]) -> Option<DirH> {
    let bytes = (name.len() * 2) as u16;
    let us = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: name.as_ptr() };
    let oa = OBJECT_ATTRIBUTES {
        Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.0,
        ObjectName: &us,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut h: HANDLE = null_mut();
    let mut iosb = IO_STATUS_BLOCK { Status: 0, Information: 0 };
    let status = unsafe {
        NtOpenFile(
            &mut h,
            FILE_LIST_DIRECTORY | SYNCHRONIZE,
            &oa,
            &mut iosb,
            FILE_SHARE_ALL,
            FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_FOR_BACKUP_INTENT,
        )
    };
    (status >= 0).then(|| DirH(h))
}

struct Entry<'a> {
    name: &'a [u16],
    attrs: u32,
    /// Reparse tag, only meaningful when `attrs` has ATTR_REPARSE.
    tag: u32,
    /// Bytes on disk.
    alloc: u64,
    stamp: i64,
    id: u64,
}

fn filetime_to_unix(ft: i64) -> i64 {
    ft / 10_000_000 - 11_644_473_600
}

/// Lists every entry of an open directory.
fn enum_handle(h: HANDLE, buf: &mut [u64], now: i64, mut f: impl FnMut(&Entry)) -> Result<(), u32> {
    let bytes = (buf.len() * 8) as u32;
    let mut class = FILE_ID_BOTH_DIRECTORY_RESTART_INFO;
    loop {
        let ok = unsafe { GetFileInformationByHandleEx(h, class, buf.as_mut_ptr() as *mut _, bytes) };
        if ok == 0 {
            let e = unsafe { GetLastError() };
            return if e == ERROR_NO_MORE_FILES { Ok(()) } else { Err(e) };
        }
        class = FILE_ID_BOTH_DIRECTORY_INFO;
        let mut p = buf.as_ptr() as *const u8;
        loop {
            let info = p as *const FILE_ID_BOTH_DIR_INFO;
            // SAFETY: the OS writes valid records, aligned to 8 bytes, into `buf`.
            let (next, entry) = unsafe {
                let len = (*info).FileNameLength as usize / 2;
                let name = std::slice::from_raw_parts(std::ptr::addr_of!((*info).FileName) as *const u16, len);
                (
                    (*info).NextEntryOffset,
                    Entry {
                        name,
                        attrs: (*info).FileAttributes,
                        tag: (*info).EaSize,
                        alloc: (*info).AllocationSize.max(0) as u64,
                        stamp: pick_stamp(
                            filetime_to_unix((*info).LastWriteTime),
                            filetime_to_unix((*info).CreationTime),
                            now,
                        ),
                        id: (*info).FileId as u64,
                    },
                )
            };
            if entry.name != [46] && entry.name != [46, 46] {
                f(&entry);
            }
            if next == 0 {
                break;
            }
            p = unsafe { p.add(next as usize) };
        }
    }
}

/// Calls `f(name, bytes on disk, last change)` for every file directly inside `dir`.
pub fn list_files(dir: &str, mut f: impl FnMut(String, u64, i64)) {
    let Some(h) = open_path(dir) else { return };
    let mut buf = vec![0u64; 8192];
    let _ = enum_handle(h.0, &mut buf, now_unix(), |e| {
        if e.attrs & ATTR_DIR == 0 {
            f(String::from_utf16_lossy(e.name), e.alloc, e.stamp);
        }
    });
}

// ---------------------------------------------------------------------------------------------
// File id table: remembers the first directory each file was seen in, to recognise hard links.

const CHUNK_BITS: usize = 16;
const CHUNK: usize = 1 << CHUNK_BITS;
const MAX_CHUNKS: usize = 4096;
const MULTI: u32 = 0x8000_0000;

struct IdTable {
    chunks: Vec<OnceLock<Box<[AtomicU32]>>>,
}

enum Sight {
    First,
    /// Seen before in directory `first`; `fresh` is true for the first repeat of this file.
    Again {
        first: u32,
        fresh: bool,
    },
}

impl IdTable {
    fn new() -> Self {
        IdTable { chunks: (0..MAX_CHUNKS).map(|_| OnceLock::new()).collect() }
    }

    fn sight(&self, rec: u64, dir: u32) -> Sight {
        let c = (rec >> CHUNK_BITS) as usize;
        if c >= MAX_CHUNKS {
            return Sight::First;
        }
        let chunk = self.chunks[c].get_or_init(|| (0..CHUNK).map(|_| AtomicU32::new(0)).collect());
        let slot = &chunk[rec as usize & (CHUNK - 1)];
        match slot.compare_exchange(0, dir + 1, Relaxed, Relaxed) {
            Ok(_) => Sight::First,
            Err(prev) => {
                let fresh = prev & MULTI == 0 && slot.fetch_or(MULTI, Relaxed) & MULTI == 0;
                Sight::Again { first: (prev & !MULTI) - 1, fresh }
            }
        }
    }

    fn is_multi(&self, rec: u64) -> bool {
        self.chunks
            .get((rec >> CHUNK_BITS) as usize)
            .and_then(|ch| ch.get())
            .map(|ch| ch[rec as usize & (CHUNK - 1)].load(Relaxed) & MULTI != 0)
            .unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------------------------

struct WinCtx<'a> {
    base: &'a Ctx,
    ids: IdTable,
}

thread_local! {
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0u64; 16 * 1024]);
}

fn visit<'s>(s: &rayon::Scope<'s>, cx: &'s WinCtx<'s>, idx: u32, h: DirH) {
    let base = cx.base;
    if base.prog.cancel.load(Relaxed) {
        return;
    }
    base.sample(idx);

    let mut subs: Vec<Sub<Vec<u16>>> = Vec::new();
    let mut bigs: Vec<BigFile> = Vec::new();
    let mut evs: Vec<LinkEv> = Vec::new();
    let mut own = Own::default();

    let res = BUF.with(|b| {
        enum_handle(h.0, &mut b.borrow_mut(), base.now, |e| {
            if e.attrs & ATTR_DIR != 0 {
                if eq_ci(e.name, ".git") {
                    own.flags |= F_GIT;
                }
                // Bit 29 of the reparse tag: junction, symlink, mount point. Entering one would count things twice.
                let link = e.attrs & ATTR_REPARSE != 0 && e.tag & 0x2000_0000 != 0;
                subs.push(Sub {
                    name: e.name.to_vec(),
                    flags: if link { F_REPARSE } else { 0 },
                    stamp: clamp_stamp(e.stamp),
                });
                return;
            }
            own.flags |= marker(e.name);
            let mut sz = e.alloc;
            let rec = e.id & REC_MASK;
            if sz > 0 {
                if let Sight::Again { first, fresh } = cx.ids.sight(rec, idx) {
                    if first != idx {
                        evs.push(LinkEv { a: first, b: idx, linked: sz, shared: if fresh { sz } else { 0 } });
                    }
                    sz = 0;
                }
            }
            own.files += 1;
            own.size += sz;
            own.newest = own.newest.max(e.stamp);
            if sz >= BIG_MIN {
                bigs.push(BigFile {
                    name: String::from_utf16_lossy(e.name).into_boxed_str(),
                    dir: idx,
                    size: sz,
                    stamp: e.stamp,
                    key: rec,
                    hard: false,
                    deleted: false,
                });
            }
        })
    });
    if res.is_err() {
        own.flags |= F_DENIED;
    }
    let start = base.commit(idx, &subs, own, &mut bigs, &mut evs);

    if subs.iter().all(|sub| sub.flags & F_REPARSE != 0) {
        return;
    }
    // All subdirectories use this handle for relative opens; it closes once the last child has opened.
    let me = Arc::new(h);
    for (k, sub) in subs.into_iter().enumerate() {
        if sub.flags & F_REPARSE != 0 {
            continue;
        }
        let (parent, child) = (me.clone(), start + k as u32);
        s.spawn(move |s| {
            let opened = open_rel(&parent, &sub.name);
            drop(parent);
            match opened {
                Some(h) => visit(s, cx, child, h),
                None => cx.base.mark_denied(child),
            }
        });
    }
}

pub(super) fn walk(base: &Ctx, root: &str, pool: &rayon::ThreadPool) {
    let cx = WinCtx { base, ids: IdTable::new() };
    match open_path(root) {
        Some(h) => pool.scope(|s| visit(s, &cx, 0, h)),
        None => base.mark_denied(0),
    }
    for b in base.big.lock().unwrap().iter_mut() {
        b.hard = cx.ids.is_multi(b.key);
    }
}
