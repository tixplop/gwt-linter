#![allow(non_snake_case)]

mod commun;

use commun::copier;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Mini fork copié dans un dossier à soi, avec ou sans `SourceLevel` ; renvoie (racine, fork).
fn fork(nom: &str, source_level: bool) -> (PathBuf, PathBuf) {
    let racine = std::env::temp_dir().join(format!("niveau-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    let fork = racine.join("fork");
    copier(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork"),
        &fork,
    );
    if source_level {
        let dossier = fork.join("com/google/gwt/dev/util/arg");
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(
            dossier.join("SourceLevel.java"),
            "package com.google.gwt.dev.util.arg;\n\
             public enum SourceLevel {\n  JAVA8(\"1.8\", \"8\"), JAVA9(\"9\", \"9\"), JAVA10(\"10\", \"10\"), JAVA11(\"11\", \"11\");\n\
             \n  SourceLevel(String a, String b) {}\n}\n",
        )
        .unwrap();
    }
    std::fs::create_dir_all(racine.join("projet")).unwrap();
    (racine, fork)
}

fn lancer(racine: &Path, fork: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(racine.join("cache"))
        .arg("--project")
        .arg(racine.join("projet"))
        .args(args)
        .output()
        .unwrap()
}

fn erreur_standard(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

#[test]
fn REQ019_AC3_niveau_detecte_dans_le_fork() {
    let (racine, fork) = fork("detecte", true);
    let o = lancer(&racine, &fork, &["--verbose"]);
    assert_eq!(o.status.code(), Some(0), "{}", erreur_standard(&o));
    assert!(erreur_standard(&o).contains("niveau Java du fork : 11\n"));
}

#[test]
fn REQ019_AC1_AC3_option_prime_sur_le_fork() {
    let (racine, fork) = fork("option", true);
    let o = lancer(
        &racine,
        &fork,
        &["--verbose", "--gwt-version", "2.8.2-acme"],
    );
    assert_eq!(o.status.code(), Some(0), "{}", erreur_standard(&o));
    assert!(erreur_standard(&o).contains("niveau Java du fork : 8\n"));
}

#[test]
fn REQ019_AC4_niveau_inconnu() {
    let (racine, fork) = fork("inconnu", false);
    let o = lancer(&racine, &fork, &["--verbose"]);
    assert_eq!(o.status.code(), Some(0), "{}", erreur_standard(&o));
    assert!(
        erreur_standard(&o)
            .contains("niveau Java du fork inconnu : fonctions du langage non vérifiées\n")
    );
}

#[test]
fn REQ019_AC2_version_illisible_ou_trop_ancienne() {
    let (racine, fork) = fork("invalide", false);
    for v in ["abc", "2.7.0"] {
        let o = lancer(&racine, &fork, &["--gwt-version", v]);
        let e = erreur_standard(&o);
        assert_eq!(o.status.code(), Some(2), "{e}");
        assert!(e.starts_with("erreur : "), "{e}");
        assert!(e.contains("--gwt-version"), "{e}");
        assert!(e.contains(v), "{e}");
    }
}

#[test]
fn REQ019_AC5_AC7_REQ012_AC4_langage_non_supporte_par_le_binaire() {
    let (racine, fork) = fork("langage", false);
    let projet = racine.join("projet");
    std::fs::create_dir_all(projet.join("com/acme/client")).unwrap();
    std::fs::create_dir_all(projet.join("com/acme/server")).unwrap();
    std::fs::write(
        projet.join("com/acme/App.gwt.xml"),
        "<module>\n  <inherits name=\"com.google.gwt.user.User\"/>\n  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n</module>\n",
    )
    .unwrap();
    std::fs::write(
        projet.join("com/acme/client/App.java"),
        "package com.acme.client;\n\npublic class App {}\n",
    )
    .unwrap();
    std::fs::write(
        projet.join("com/acme/client/Vue.java"),
        "package com.acme.client;\n\npublic class Vue {\n    void m() {\n        var v = 1;\n    }\n}\nrecord P(int x) { }\n",
    )
    .unwrap();
    std::fs::write(
        projet.join("com/acme/server/Dao.java"),
        "package com.acme.server;\n\nrecord Q(int x) { }\n",
    )
    .unwrap();
    let o = lancer(&racine, &fork, &["--gwt-version", "2.8.2"]);
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "com/acme/client/Vue.java:5:9: erreur [langage-non-supporte] var pour une variable locale : Java 10 requis, le fork accepte Java 8\n\
         com/acme/client/Vue.java:8:1: erreur [langage-non-supporte] record : Java 16 requis, le fork accepte Java 8\n\
         2 erreur(s), 0 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(1));
    let j = lancer(
        &racine,
        &fork,
        &["--gwt-version", "2.8.2", "--format", "json"],
    );
    assert_eq!(j.status.code(), Some(1));
    let json = String::from_utf8_lossy(&j.stdout);
    assert_eq!(
        json.matches("\"regle\":\"langage-non-supporte\"").count(),
        2,
        "{json}"
    );
    assert!(json.contains("\"erreurs\":2"), "{json}");
}
