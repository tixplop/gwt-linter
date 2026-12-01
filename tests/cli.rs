#![allow(non_snake_case)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(name: &str, args: &[&str]) -> Output {
    let dir: PathBuf = std::env::temp_dir().join(format!("cli-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("X.java"), "class X {}").unwrap();
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::write(dir.join("a/A.java"), "class A {}").unwrap();
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .args(args)
        .arg("--cache-dir")
        .arg(dir.join("cache"))
        .current_dir(&dir)
        .output()
        .unwrap()
}

#[test]
fn REQ014_AC4_option_inconnue() {
    let o = run("inconnue", &["--fork", ".", "--nimporte"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(!o.stderr.is_empty());
}

#[test]
fn REQ014_AC4_fork_manquant() {
    let o = run("fork", &[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--fork"));
}

#[test]
fn REQ014_AC4_projet_absent() {
    let o = run("projet", &["--fork", ".", "--project", "nexiste-pas"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("nexiste-pas"));
}

#[test]
fn REQ014_AC4_usage_valide_sort_en_0() {
    let o = run(
        "ok",
        &[
            "--fork",
            ".",
            "--lib",
            "a",
            "--format",
            "json",
            "--verbose",
            "X.java",
        ],
    );
    assert_eq!(o.status.code(), Some(0));
}
