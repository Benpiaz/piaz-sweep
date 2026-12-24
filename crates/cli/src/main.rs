//! `piaz-sweep`: see what fills a drive, from a terminal. Read-only: nothing here deletes files.

use piaz_sweep_core::{analyze, format::size, guard, i18n, os, scan, selftest};
use serde::Serialize;
use std::process::ExitCode;
use std::sync::Arc;

const HELP: &str = "\
piaz-sweep: see what fills a drive

USAGE
  piaz-sweep scan [PATH] [OPTIONS]   Scan a drive or folder and report what takes space
  piaz-sweep drives [--json]         List drives with their free space
  piaz-sweep selftest [FOLDER]       Check the engine on this machine (uses a temporary folder)

OPTIONS FOR scan
  --json              Print everything as JSON
  --top N             Entries per section (default 15)
  --days N            Unused for at least N days (default 180)
  --min-gb N          Unused items of at least N GB (default 1)
  --unreadable        Also list the folders that could not be read
  --lang CODE         Language of names and notes: en, vi

  -h, --help          Show this help
  -V, --version       Show the version

This command never deletes anything. Deleting happens in the Piaz Sweep app, after you confirm.";

struct Options {
    path: String,
    json: bool,
    top: usize,
    days: i64,
    min_gb: f64,
    unreadable: bool,
}

#[derive(Serialize)]
struct Report {
    root: String,
    bytes: u64,
    files: u32,
    folders: u32,
    unreadable: u64,
    elapsed_ms: u64,
    drive_total: u64,
    drive_free: u64,
    largest: Vec<analyze::Row>,
    suggestions: Vec<analyze::Group>,
    unused: Vec<analyze::Row>,
    unreadable_paths: Vec<String>,
}

fn default_root() -> String {
    if cfg!(windows) {
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\"
    } else {
        "/".into()
    }
}

fn parse_scan(args: &[String]) -> Result<Options, String> {
    let mut o = Options { path: default_root(), json: false, top: 15, days: 180, min_gb: 1.0, unreadable: false };
    let mut it = args.iter();
    let mut path_seen = false;
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--json" => o.json = true,
            "--unreadable" => o.unreadable = true,
            "--top" => o.top = value()?.parse().map_err(|_| "--top needs a whole number")?,
            "--days" => o.days = value()?.parse().map_err(|_| "--days needs a whole number")?,
            "--min-gb" => o.min_gb = value()?.parse().map_err(|_| "--min-gb needs a number")?,
            "--lang" => {
                i18n::set_lang(value()?);
            }
            _ if a.starts_with('-') => return Err(format!("unknown option {a}")),
            _ if path_seen => return Err(format!("unexpected argument {a}")),
            _ => {
                o.path = a.clone();
                path_seen = true;
            }
        }
    }
    if o.min_gb.is_nan() || o.min_gb < 0.0 || o.days < 0 {
        return Err("--min-gb and --days cannot be negative".into());
    }
    Ok(o)
}

fn report(o: &Options) -> Result<Report, String> {
    let admin = os::is_admin();
    if admin {
        os::raise_privileges();
    }
    let g = guard::Guard::new(admin);
    let sc = scan::run(&o.path, Arc::new(scan::Progress::default()))?;
    let (drive_total, drive_free) = os::space(&sc.root);
    let top = |mut rows: Vec<analyze::Row>| {
        rows.truncate(o.top);
        rows
    };
    let mut unreadable_paths = Vec::new();
    if o.unreadable {
        let denied = |&i: &u32| sc.nodes[i as usize].flags & scan::F_DENIED != 0;
        unreadable_paths = (0..sc.nodes.len() as u32).filter(denied).map(|i| sc.path_of(i)).collect();
    }
    let mut suggestions = sc.suggestions(&g);
    for s in &mut suggestions {
        s.items.truncate(o.top);
    }
    Ok(Report {
        bytes: sc.nodes[0].size,
        files: sc.nodes[0].files,
        folders: sc.nodes[0].dirs,
        unreadable: sc.denied,
        elapsed_ms: sc.elapsed_ms,
        drive_total,
        drive_free,
        largest: top(sc.children(0, &g)),
        suggestions,
        unused: top(sc.stale(&g, (o.min_gb * 1e9) as u64, o.days, false)),
        unreadable_paths,
        root: sc.root,
    })
}

fn print(r: &Report, o: &Options) {
    println!(
        "{}  {} in {} files and {} folders, {:.1} s",
        r.root,
        size(r.bytes),
        r.files,
        r.folders,
        r.elapsed_ms as f64 / 1000.0
    );
    println!("Drive: {} free of {}", size(r.drive_free), size(r.drive_total));
    if r.unreadable > 0 {
        println!("{} folders could not be read (missing permission)", r.unreadable);
    }
    let line = |bytes: u64, text: &str| println!("{:>10}  {text}", size(bytes));

    println!("\nLargest");
    r.largest.iter().for_each(|x| line(x.size, &x.name));

    println!("\nCleanup suggestions");
    for g in &r.suggestions {
        let note = ["safe", "think first", "view only"][g.risk.min(2) as usize];
        line(g.total, &format!("{} ({note})", g.title));
        for x in g.items.iter().take(3) {
            println!("              {:>10}  {}", size(x.size), x.path);
        }
    }

    println!("\nUnused for {} days or more", o.days);
    r.unused.iter().for_each(|x| line(x.size, &x.path));

    if o.unreadable {
        println!("\nCould not be read");
        r.unreadable_paths.iter().for_each(|p| println!("  {p}"));
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => println!("{HELP}"),
        Some("-V" | "--version") => println!("piaz-sweep {}", env!("CARGO_PKG_VERSION")),
        _ if rest.iter().any(|a| a == "-h" || a == "--help") => println!("{HELP}"),
        Some("scan") => {
            let o = parse_scan(rest)?;
            let r = report(&o)?;
            if o.json {
                println!("{}", serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?);
            } else {
                print(&r, &o);
            }
        }
        Some("drives") => {
            let drives = os::drives();
            if rest.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&drives).map_err(|e| e.to_string())?);
            } else {
                for d in drives {
                    println!("{:<16} {:>9} free of {:>9}  {}", d.name, size(d.free), size(d.total), d.root);
                }
            }
        }
        Some("selftest") => {
            let folder = rest.first().cloned().unwrap_or_else(|| std::env::temp_dir().to_string_lossy().into_owned());
            return Ok(selftest::run(&folder));
        }
        Some(other) => return Err(format!("unknown command {other}")),
    }
    Ok(true)
}

fn main() -> ExitCode {
    // `piaz-sweep scan | head` should end quietly instead of failing on a closed pipe.
    #[cfg(unix)]
    // SAFETY: restores a signal's default handling before any thread exists.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("piaz-sweep: {e}\nTry 'piaz-sweep --help'.");
            ExitCode::from(2)
        }
    }
}
