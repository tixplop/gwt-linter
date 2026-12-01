#![allow(non_snake_case)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn dossier(nom: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cache-it-{nom}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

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

fn mini_copie(d: &Path) -> PathBuf {
    let fork = d.join("fork");
    copier(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork"),
        &fork,
    );
    fork
}

fn lancer(d: &Path, fork: &Path, libs: &[&Path]) -> Output {
    // Projet vide : le fork copié dans `d` ne doit pas être analysé comme un projet.
    let projet = d.join("projet");
    std::fs::create_dir_all(&projet).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"));
    c.arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(d.join("cache"))
        .arg("--verbose")
        .arg("--project")
        .arg(&projet)
        .current_dir(d);
    for l in libs {
        c.arg("--lib").arg(l);
    }
    c.output().unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const LU: &str = "index lu depuis le cache";
const REGENERE: &str = "index regénéré";

#[test]
fn REQ002_AC1_AC2_cache_lu_puis_regenere_apres_changement() {
    let d = dossier("fork");
    let fork = mini_copie(&d);
    let o = lancer(&d, &fork, &[]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(err(&o).contains(REGENERE) && !err(&o).contains(LU));

    let o = lancer(&d, &fork, &[]);
    assert!(
        err(&o).contains(LU) && !err(&o).contains(REGENERE),
        "{}",
        err(&o)
    );

    // modifié (taille changée)
    let f = fork.join("com/google/gwt/emul/java/lang/String.java");
    let mut texte = std::fs::read_to_string(&f).unwrap();
    texte.push_str("\n// modifié\n");
    std::fs::write(&f, texte).unwrap();
    assert!(err(&lancer(&d, &fork, &[])).contains(REGENERE));
    assert!(err(&lancer(&d, &fork, &[])).contains(LU));

    // ajouté
    std::fs::write(
        fork.join("com/google/gwt/emul/java/lang/Neuf.java"),
        "package java.lang; class Neuf {}",
    )
    .unwrap();
    assert!(err(&lancer(&d, &fork, &[])).contains(REGENERE));
    assert!(err(&lancer(&d, &fork, &[])).contains(LU));

    // supprimé
    std::fs::remove_file(fork.join("com/google/gwt/emul/java/lang/Neuf.java")).unwrap();
    assert!(err(&lancer(&d, &fork, &[])).contains(REGENERE));
    assert!(err(&lancer(&d, &fork, &[])).contains(LU));
}

#[test]
fn REQ003_AC1_lib_dossier_et_jar_mis_en_cache() {
    let d = dossier("lib");
    let fork = mini_copie(&d);
    let lib = d.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("L.java"), "package l; public class L {}").unwrap();
    let jar = d.join("lib.jar");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
    z.start_file("m/M.java", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"package m; public class M {}").unwrap();
    z.finish().unwrap();

    let o = lancer(&d, &fork, &[&lib, &jar]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(err(&o).matches(REGENERE).count(), 3, "{}", err(&o));
    let o = lancer(&d, &fork, &[&lib, &jar]);
    assert_eq!(err(&o).matches(LU).count(), 3, "{}", err(&o));
    assert!(!err(&o).contains(REGENERE));

    // modifier la lib ne regénère que la lib
    std::fs::write(lib.join("L.java"), "package l; public class L { int x; }").unwrap();
    let o = lancer(&d, &fork, &[&lib, &jar]);
    assert_eq!(err(&o).matches(REGENERE).count(), 1, "{}", err(&o));
    assert_eq!(err(&o).matches(LU).count(), 2, "{}", err(&o));
}

#[test]
fn REQ003_AC3_lib_absente_code_2() {
    let d = dossier("absente");
    let fork = mini_copie(&d);
    let o = lancer(&d, &fork, &[&d.join("rien")]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("rien"), "{}", err(&o));
}
