//! Checks the engine on a real machine: `piaz-sweep selftest <folder>`.
//!
//! Builds a small tree inside the given folder, then checks scanning, hard link accounting, the
//! protection rules, permanent deletion (which must not follow links) and the Trash. It only touches
//! what it created itself.

use crate::{delete, format, guard, os, scan};
use std::fs;
use std::path::{Path, PathBuf, MAIN_SEPARATOR_STR};
use std::sync::Arc;

const MB: u64 = 1 << 20;

struct Report {
    failed: u32,
}

impl Report {
    fn check(&mut self, name: &str, ok: bool, detail: String) {
        if !ok {
            self.failed += 1;
        }
        println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
    }
}

fn blob(path: &Path, mb: u64) {
    // Non-zero data, so the file system really allocates it (runs of zeros may be stored sparsely).
    let chunk: Vec<u8> = (0..MB).map(|i| (i * 31 % 251) as u8 + 1).collect();
    fs::write(path, chunk.repeat(mb as usize)).unwrap();
}

#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) -> bool {
    // mklink only understands backslashes.
    let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
    std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(win(link))
        .arg(win(target))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
#[cfg(not(windows))]
fn link_dir(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().replace('/', MAIN_SEPARATOR_STR)
}

/// Runs every check and prints one line each. Returns whether all of them passed.
pub fn run(base: &str) -> bool {
    let mut r = Report { failed: 0 };
    let admin = os::is_admin();
    let g = guard::Guard::new(admin);
    println!(
        "piaz-sweep {} selftest os={} arch={} admin={admin}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    // The real path: on macOS the temporary folder goes through the link /var → /private/var.
    let base = scan::normalize_root(base).unwrap_or_else(|_| base.to_string());
    let root: PathBuf = Path::new(&base).join(format!("piaz-sweep-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let long = "deep/".repeat(40);
    for d in ["a/sub/deep", &format!("a/{long}"), "keep", "hard", "hard2", "trashme", "Thư mục tiếng Việt"] {
        // The longest path needs the literal form on Windows.
        fs::create_dir_all(
            PathBuf::from(literal(&root)).join(d.trim_end_matches('/').replace('/', MAIN_SEPARATOR_STR)),
        )
        .unwrap();
    }
    blob(&root.join("a/big.bin"), 20);
    blob(&root.join("a/sub/deep/x.bin"), 5);
    blob(&root.join("hard/one.bin"), 4);
    blob(&root.join("trashme/t.bin"), 1);
    blob(&root.join("Thư mục tiếng Việt/ghi chú.bin"), 1);
    fs::write(root.join("a/ro.txt"), "read-only").unwrap();
    let mut perm = fs::metadata(root.join("a/ro.txt")).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(root.join("a/ro.txt"), perm).unwrap();
    fs::write(root.join("keep/canary.txt"), "must survive").unwrap();
    let hard = fs::hard_link(root.join("hard/one.bin"), root.join("hard2/two.bin")).is_ok();
    let link = link_dir(&root.join("keep"), &root.join("a/link"));
    r.check("fixture", hard && link, format!("hard link={hard} folder link={link} in {}", s(&root)));

    // 1. Scanning
    let mut sc = match scan::run(&s(&root), Arc::new(scan::Progress::default())) {
        Ok(sc) => sc,
        Err(e) => {
            r.check("scan", false, e);
            return false;
        }
    };
    let total = sc.nodes[0].size;
    let mb = |b: u64| format!("{:.2} MB", b as f64 / MB as f64);
    // 20 + 5 + 4 (hard link counted once) + 1 + 1 MB, plus a few KB for small files and block rounding.
    r.check("scan.total", (31 * MB..32 * MB).contains(&total), format!("{} (expected about 31)", mb(total)));
    r.check("scan.files", sc.nodes[0].files == 8, format!("{} files (expected 8)", sc.nodes[0].files));
    let find = |sc: &scan::Scan, rel: &str| sc.find(&scan::join(&sc.root, &rel.replace('/', MAIN_SEPARATOR_STR)));
    let a_size = find(&sc, "a").map(|i| sc.fsize(i)).unwrap_or(0);
    r.check(
        "scan.folder",
        (25 * MB..26 * MB).contains(&a_size),
        format!("folder a = {} (expected about 25, without the link's target)", mb(a_size)),
    );
    let both = [find(&sc, "hard"), find(&sc, "hard2")];
    let free: u64 = both.iter().map(|i| i.map_or(1, |i| sc.fsize(i))).sum();
    let shared: u64 = both.iter().flatten().map(|&i| sc.hard(i)).sum();
    r.check(
        "scan.hardlink",
        free == 0 && shared == 8 * MB,
        format!("deleting either side alone frees {free} bytes, {} recorded as shared (expected 0 and 8)", mb(shared)),
    );
    r.check("scan.unicode", find(&sc, "Thư mục tiếng Việt").is_some(), "found a folder with a Vietnamese name".into());
    let mut listed = 0;
    scan::list_files(&s(&root.join("a")), |_, _, _| listed += 1);
    r.check("scan.list_files", listed == 2, format!("{listed} files directly in a (expected 2)"));

    // 2. Every question the window can ask works on this tree
    let groups = sc.suggestions(&g).len();
    let (stale, big) = (sc.stale(&g, MB, 0, true).len(), sc.big_files(&g, "all", 0).len());
    r.check("analyze", big == 1, format!("{groups} suggestions, {stale} unused items, {big} large file (expected 1)"));
    let map = sc.map(0, &g);
    let in_map = map.as_ref().map_or(0, |m| m.kids.iter().map(|k| k.row.size).sum::<u64>());
    r.check("map", in_map > 26 * MB && in_map <= total, format!("{} drawn of {}", mb(in_map), mb(total)));

    // 3. Protection rules
    let mut locked: Vec<String> = if cfg!(windows) {
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        ["", "Windows\\System32", "Users", "pagefile.sys", "Temp\\..\\Windows"]
            .iter()
            .map(|p| format!("{sys}\\{p}"))
            .collect()
    } else {
        ["/", "/usr/bin", "/tmp/../usr"].map(String::from).to_vec()
    };
    if cfg!(target_os = "macos") {
        locked.extend(["/System/Library", "/Users", "/Library"].map(String::from));
    }
    locked.push(g.home.clone());
    let leaks: Vec<&String> = locked.iter().filter(|p| g.check(p).0 != guard::LOCKED).collect();
    r.check("guard.locked", leaks.is_empty(), format!("{} system paths, not locked: {leaks:?}", locked.len()));
    let own = g.check(&s(&root.join("a")));
    r.check("guard.fixture", own.0 < guard::LOCKED, format!("test folder has level {} ({})", own.0, own.1));

    // 4. Permanent deletion: read-only files and very long paths go, the target of a link stays
    let ctl = delete::DelCtl::default();
    let res = delete::remove(Path::new(&s(&root.join("a"))), &ctl);
    r.check("delete.permanent", res.is_ok() && !root.join("a").exists(), format!("{res:?}"));
    r.check(
        "delete.link_safe",
        root.join("keep/canary.txt").is_file(),
        "the file behind the link is still there".into(),
    );
    sc.forget(&s(&root.join("a")), a_size);
    let after = sc.nodes[0].size;
    r.check("tree.update", after + a_size == total, format!("tree shrank by {}", mb(total - after)));

    // 5. Trash (on Windows this would leave an item behind in the user's Recycle Bin)
    if cfg!(target_os = "macos") {
        let victim = root.join("trashme");
        let res = os::trash(&s(&victim), 0);
        r.check("trash", res.is_ok() && !victim.exists(), format!("{res:?}"));
        let vol = os::volume_of(&s(&root));
        let (bytes, items) = os::recycle_info(&vol);
        // Reading the Trash needs Full Disk Access, which a terminal or CI runner may not have.
        println!("INFO trash.info: Trash of {vol} holds {items} items, {bytes} bytes");
        // Remove exactly the item just trashed, nothing else.
        if let Ok(home) = std::env::var("HOME") {
            let mine = Path::new(&home).join(".Trash").join("trashme");
            if mine.join("t.bin").is_file() {
                let _ = fs::remove_dir_all(&mine);
            }
        }
    }

    // 6. Drives
    let drives = os::drives();
    let (size, avail) = os::space(&s(&root));
    r.check(
        "os.drives",
        !drives.is_empty() && size > 0 && avail <= size,
        format!(
            "{} found; the test folder's drive has {} free of {}",
            drives.len(),
            format::size(avail),
            format::size(size)
        ),
    );

    let _ = fs::remove_dir_all(literal(&root));
    r.check("cleanup", !root.exists(), "removed the test folder".into());
    println!("{}", if r.failed == 0 { "SELFTEST OK".to_string() } else { format!("SELFTEST: {} FAILED", r.failed) });
    r.failed == 0
}

/// The path without Windows' 260 character limit.
fn literal(p: &Path) -> String {
    if cfg!(windows) {
        format!(r"\\?\{}", s(p))
    } else {
        s(p)
    }
}
