//! Runs the real program against folders made for the test.

use std::fs;
use std::process::{Command, Output};

fn sweep(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_piaz-sweep")).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn selftest_passes() {
    let dir = tempfile::tempdir().unwrap();
    let out = sweep(&["selftest", dir.path().to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stdout));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "the self-test left something behind");
}

#[test]
fn scan_reports_json_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("sub/a.bin"), vec![7u8; 300_000]).unwrap();
    fs::write(dir.path().join("b.bin"), vec![7u8; 100_000]).unwrap();
    let out = sweep(&["scan", dir.path().to_str().unwrap(), "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["files"], 2);
    assert_eq!(r["folders"], 1);
    assert!((400_000..500_000).contains(&r["bytes"].as_u64().unwrap()), "{r}");
    assert_eq!(r["largest"][0]["name"], "sub");
    assert!(dir.path().join("sub/a.bin").is_file() && dir.path().join("b.bin").is_file());
}

#[test]
fn wrong_arguments_are_refused() {
    for args in
        [&["clean"][..], &["scan", "--nope"], &["scan", "--top"], &["scan", "--days", "-3"], &["scan", "a", "b"]]
    {
        let out = sweep(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(text(&out.stderr).contains("--help"), "{args:?}");
    }
    assert!(text(&sweep(&["--version"]).stdout).starts_with("piaz-sweep "));
}
