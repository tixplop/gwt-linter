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

const AIDE: &str = "Pour plus d'informations, lancez « gwt-fork-linter --help ».";

fn verifie_francais(o: &Output, contient: &str) {
    let e = String::from_utf8_lossy(&o.stderr).to_string();
    assert_eq!(o.status.code(), Some(2), "{e}");
    assert!(e.starts_with("erreur : "), "{e}");
    assert!(e.contains(contient), "{e}");
    assert!(e.contains(AIDE), "{e}");
    for interdit in ["error:", "Usage:", "For more information", "tip:"] {
        assert!(!e.contains(interdit), "{e}");
    }
}

#[test]
fn REQ014_AC6_option_inconnue() {
    verifie_francais(
        &run("fr-inconnue", &["--fork", ".", "--nimporte"]),
        "--nimporte",
    );
}

#[test]
fn REQ014_AC6_fork_manquant() {
    verifie_francais(&run("fr-fork", &[]), "--fork");
}

#[test]
fn REQ014_AC6_format_invalide() {
    verifie_francais(
        &run("fr-format", &["--fork", ".", "--format", "xml"]),
        "xml",
    );
}

#[test]
fn REQ014_AC6_option_sans_valeur() {
    verifie_francais(&run("fr-sansvaleur", &["--fork"]), "--fork");
}

#[test]
fn REQ014_AC6_aide_et_version_inchanges() {
    let o = run("fr-aide", &["--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).contains("--fork"));
    let o = run("fr-version", &["--version"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).contains("gwt-fork-linter"));
}
