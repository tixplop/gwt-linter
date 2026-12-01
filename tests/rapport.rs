#![allow(non_snake_case)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CASSE: &str = "com/acme/client/Casse.java";
const MODULE: &str = "com/acme/App.gwt.xml";

fn copier(de: &Path, vers: &Path) {
    std::fs::create_dir_all(vers).unwrap();
    for e in std::fs::read_dir(de).unwrap() {
        let e = e.unwrap();
        let cible = vers.join(e.file_name());
        if e.path().is_dir() {
            copier(&e.path(), &cible);
        } else {
            std::fs::copy(e.path(), cible).unwrap();
        }
    }
}

/// Projet de test copié dans son propre dossier ; renvoie (racine, dossier du projet).
fn projet(nom: &str) -> (PathBuf, PathBuf) {
    let racine = std::env::temp_dir().join(format!("rapport-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    let proj = racine.join("projet");
    let manifeste = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    copier(
        &manifeste.join("tests/fixtures/projets/avertissements"),
        &proj,
    );
    (racine, proj)
}

fn lancer(racine: &Path, cwd: &Path, args: &[&str]) -> Output {
    let fork = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(racine.join("cache"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn sortie(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn REQ004_AC5_REQ012_AC2_module_introuvable_sans_effet_sur_le_code() {
    let (racine, proj) = projet("module");
    // Le projet par défaut est le dossier courant (REQ014_AC1).
    let o = lancer(&racine, &proj, &[]);
    assert_eq!(o.status.code(), Some(0));
    let texte = sortie(&o);
    assert!(
        texte.contains(&format!(
            "{MODULE}:3:3: avertissement [module-introuvable] module hérité introuvable : com.acme.Absent\n"
        )),
        "{texte}"
    );
    assert!(!texte.contains("com.google.gwt.user.User"));
}

#[test]
fn REQ015_AC1_REQ012_AC1_AC3_syntaxe_position_et_resume() {
    let (racine, proj) = projet("syntaxe");
    let o = lancer(&racine, &proj, &["--project", "."]);
    assert_eq!(o.status.code(), Some(0));
    let texte = sortie(&o);
    assert_eq!(
        texte,
        format!(
            "{MODULE}:3:3: avertissement [module-introuvable] module hérité introuvable : com.acme.Absent\n\
             {CASSE}:4:11: avertissement [fichier-non-analysable] fichier non analysable\n\
             0 erreur(s), 2 avertissement(s)\n"
        )
    );
}

#[test]
fn REQ015_AC2_fichier_non_utf8() {
    let (racine, proj) = projet("utf8");
    std::fs::write(proj.join("com/acme/client/Bad.java"), [0x63, 0xff, 0xfe]).unwrap();
    // Hors code client : ignoré.
    std::fs::write(proj.join("com/acme/server/Bad.java"), [0xff, 0xfe]).unwrap();
    let o = lancer(&racine, &racine, &["--project", "projet"]);
    assert_eq!(o.status.code(), Some(0));
    let texte = sortie(&o);
    assert!(
        texte.contains(
            "com/acme/client/Bad.java:1:1: avertissement [fichier-non-analysable] fichier non analysable\n"
        ),
        "{texte}"
    );
    assert!(!texte.contains("server/Bad.java"), "{texte}");
    assert!(
        texte.ends_with("0 erreur(s), 3 avertissement(s)\n"),
        "{texte}"
    );
}

#[test]
fn REQ013_AC1_AC2_json_sans_autre_texte_et_code_retour() {
    let (racine, proj) = projet("json");
    let o = lancer(
        &racine,
        &racine,
        &["--project", "projet", "--format", "json"],
    );
    assert_eq!(o.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("un seul objet JSON");
    assert_eq!(v["erreurs"], 0);
    assert_eq!(v["avertissements"], 2);
    assert_eq!(
        v["diagnostics"][1],
        serde_json::json!({
            "fichier": CASSE, "ligne": 4, "colonne": 11, "niveau": "avertissement",
            "regle": "fichier-non-analysable", "message": "fichier non analysable"
        })
    );
    assert_eq!(v["diagnostics"][0]["regle"], "module-introuvable");
    assert_eq!(v["diagnostics"][0]["fichier"], MODULE);
    assert!(proj.is_dir());
}

#[test]
fn REQ014_AC2_AC3_fichiers_cibles_et_ignores() {
    let (racine, proj) = projet("cibles");
    // Fichier ciblé : le rapport se limite à lui.
    let o = lancer(&racine, &proj, &["com/acme/client/Ok.java"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(sortie(&o), "0 erreur(s), 0 avertissement(s)\n");
    // Fichier cassé ciblé, avec des fichiers à ignorer sans message : hors client, non Java, absent.
    let o = lancer(
        &racine,
        &proj,
        &[
            CASSE,
            "com/acme/server/Dao.java",
            MODULE,
            "absent/Rien.java",
        ],
    );
    assert_eq!(o.status.code(), Some(0));
    assert!(o.stderr.is_empty());
    assert_eq!(
        sortie(&o),
        format!(
            "{CASSE}:4:11: avertissement [fichier-non-analysable] fichier non analysable\n\
             0 erreur(s), 1 avertissement(s)\n"
        )
    );
}
