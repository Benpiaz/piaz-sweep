# How Piaz Sweep works

```
ui/  (HTML, CSS, JS)          draws the window, holds the selection
  │  Tauri commands and events
crates/app                    the commands the window may call
  │
crates/core                   scan → analyse → guard → delete
  │
crates/cli                    the same engine from a terminal, read-only
```

The engine knows nothing about the window. Everything that decides whether a file may be deleted is in
`crates/core`.

## Scanning

`scan/mod.rs` holds what is shared, `scan/windows.rs` and `scan/unix.rs` read one directory. Every directory
is its own task on a [Rayon](https://github.com/rayon-rs/rayon) thread pool.

**Windows.** Two things make it fast:

- Each directory is opened relative to its parent's handle with `NtOpenFile`, so the kernel does not walk the
  path from the root again.
- `GetFileInformationByHandleEx` returns a whole batch of entries with their real size on disk and file id, so
  no file has to be opened.

After that, nearly all the time is spent inside Windows: the file system and the virus scanner.

**macOS and Linux.** `read_dir` gives the entry type for free, then each file costs one `fstatat`. When
scanning from `/`, other volumes and virtual file systems are skipped, and so is `/System/Volumes`, which shows
the same data a second time.

**The tree.** A full drive has about a million directories, so a node is 56 bytes and all names share one
string. A test keeps the node at that size. Files are only added up, except those of 16 MB or more, which are
kept for the list of largest files.

## Hard links and honest sizes

A file with several hard links takes its space once. The first place it is seen gets the bytes. When it turns
up again elsewhere, both places remember the shared bytes on every level below their common ancestor.
`fsize()` is then what the drive gains if you delete *only* that folder. The shared part is shown separately.

On Windows links are recognised with a table indexed by file id, on macOS and Linux by link count and inode.

## Analysis

`analyze.rs` answers what the tabs ask, all from the tree in memory:

- **Suggestions** come from a table of known locations (`KNOWN`), the temporary folders, and a walk that
  recognises folders by what is in them: `CACHEDIR.TAG`, `pyvenv.cfg`, a `package.json` next to `.next`.
- **Unused** goes down from the root and stops at the topmost folder in which nothing changed. "Changed" is the
  newer of modified and created, because unpacked and copied files keep their old modification date.
- **Apps** groups folders by name over the places where apps keep things.

`map.rs` prepares the space map: it always splits the largest box next, up to 1,400 boxes, so detail goes where
the space is. The layout itself is in `ui/treemap.js`.

## Protection

`guard.rs` gives every path a level: OK, think first, or locked.

1. A path has to be plain: full, without `.` or `..`, in the form the scanner produces. The rules compare text,
   so anything else is refused. The scanner also resolves the root you type, so short names such as
   `C:\PROGRA~1`, junctions and SUBST drives cannot hide where a folder really is.
2. Anchors are locked, together with everything above them: drive roots, the home folder and its main folders,
   program folders, the app's own folder.
3. System rules differ per system, followed by rules for the home folder.

The window uses the level to show a lock. That is a courtesy. The delete command asks `check()` again for every
path.

## Deleting

Permanent deletion (`delete.rs`) works through a folder in parallel. A link is removed as a link. On Windows it
uses the literal `\\?\` form of the path, which has no length limit and keeps names that end in a dot apart from
their neighbours. Moving to the Recycle Bin or Trash is left to the system. Afterwards the tree in memory is
corrected, so no second scan is needed.

## The window

Plain JavaScript without a framework or build step.

- The lists build only the rows around the visible part, and only when scrolling passes a mark every six rows.
- Texts are looked up by their English original (`ui/i18n.js`, `core/src/i18n.rs`), from one JSON file per
  language that engine and window share.
- On Windows, WebView2 is asked to release memory after 20 seconds in the background.

## Updates

`crates/app/src/update.rs`, on top of Tauri's updater. The window asks for a look when it starts and every six
hours. `latest.json` on the newest release names the version, the file for each system and its signature.

- The download stays in memory until its signature is checked against the key in `tauri.conf.json`. The signature
  covers the version number, so an old file cannot be offered as a new version.
- It is put in place when the app closes, or at once through **Restart now**. On Windows the installer runs
  without a window; on macOS the bundle is swapped in one step.
- It waits while a scan or a deletion runs, while another window of the app is open (each holds a shared lock on
  `open.lock`), and while Windows shuts down.
- A portable copy, one that runs from its disk image, and one that runs as administrator only say that a new
  version is out.

## Checking it

- `cargo test --workspace` runs unit tests, and the self-test on a small tree it creates: totals, hard links,
  Unicode names, very long paths, protection, deletion behind links.
- `piaz-sweep selftest` runs that same self-test on any computer.
- `PIAZ_SWEEP_PERF=result.json PIAZ_SWEEP_PERF_ROOT=/ piaz-sweep-app` opens the real window, scans, scrolls,
  switches tabs and languages, writes the timings to the file and quits. Every release has to pass this on
  Windows and macOS before it is published. `PIAZ_SWEEP_PERF_HOLD=1` keeps the window open.
- `tools/release/try-update.mjs` installs an older version, lets it update itself to the files about to be
  published and checks the result. Every release has to pass this too.
- `PIAZ_SWEEP_THREADS=8` sets the number of scanning threads.
