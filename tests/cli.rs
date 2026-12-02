#![allow(non_snake_case)]

use gwt_fork_linter::rapport::{Niveau, Regle};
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
fn REQ014_AC6_version_seule() {
    let o = run("fr-version", &["--version"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).contains("gwt-fork-linter"));
}

#[test]
fn REQ014_AC7_AC8_AC9_aide_complete_en_francais() {
    for (nom, opt) in [("fr-aide-long", "--help"), ("fr-aide-court", "-h")] {
        let o = run(nom, &[opt]);
        assert_eq!(o.status.code(), Some(0));
        assert!(o.stderr.is_empty());
        let s = String::from_utf8_lossy(&o.stdout).to_string();
        for interdit in [
            "Usage:",
            "Options:",
            "Arguments:",
            "Print help",
            "Print version",
        ] {
            assert!(!s.contains(interdit), "{interdit} dans l'aide");
        }
        for attendu in [
            "--fork",
            "--lib",
            "--project",
            "--gwt-version",
            "--module",
            "--verifier-libs",
            "--libs-strictes",
            "--format",
            "--cache-dir",
            "--verbose",
            "--help",
            "--version",
            "fichiers",
            "`.`",
            "`text`",
            "`json`",
            "Utilisation :",
            "Exemples :",
            "Codes retour :",
            "<fichier>:<ligne>:<colonne>:",
        ] {
            assert!(s.contains(attendu), "{attendu} absent de l'aide");
        }
        let apres_codes = &s[s.find("Codes retour :").unwrap()..];
        for code in ["0 :", "1 :", "2 :"] {
            assert!(
                apres_codes.contains(code),
                "code {code} absent après Codes retour"
            );
        }
        let debut_erreurs = s.find("Erreurs :").unwrap();
        let debut_avert = s.find("Avertissements (").unwrap();
        assert!(debut_erreurs < debut_avert);
        for r in Regle::TOUTES {
            let pos = s
                .find(r.identifiant())
                .unwrap_or_else(|| panic!("règle {} absente", r.identifiant()));
            match r.niveau() {
                Niveau::Erreur => assert!(
                    pos > debut_erreurs && pos < debut_avert,
                    "{}",
                    r.identifiant()
                ),
                Niveau::Avertissement => assert!(pos > debut_avert, "{}", r.identifiant()),
            }
        }
        assert!(s.matches("gwt-fork-linter --fork").count() >= 4);
    }
}

#[test]
fn REQ014_AC1_ligne_d_utilisation() {
    let o = run("fr-utilisation", &["--help"]);
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    let ligne = s.lines().find(|l| l.starts_with("Utilisation :")).unwrap();
    assert_eq!(
        ligne,
        "Utilisation : gwt-fork-linter --fork <chemin> [--lib <chemin>]… [--project <dossier>] [--gwt-version <version>] [--module <nom>]… [--verifier-libs] [--libs-strictes] [--format text|json] [--cache-dir <dossier>] [--verbose] [fichiers…]"
    );
}
