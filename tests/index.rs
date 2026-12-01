#![allow(non_snake_case)]

use gwt_fork_linter::index::{Index, Origine};
use gwt_fork_linter::sources;
use std::io::Write;
use std::path::{Path, PathBuf};

fn fichiers(dossier: &Path, prefixe: &str, sortie: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dossier).unwrap() {
        let e = e.unwrap();
        let nom = format!("{prefixe}{}", e.file_name().to_string_lossy());
        if e.path().is_dir() {
            fichiers(&e.path(), &format!("{nom}/"), sortie);
        } else {
            sortie.push((nom, e.path()));
        }
    }
}

#[test]
fn REQ001_AC2_jar_identique_au_dossier() {
    let fork = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    let dir = std::env::temp_dir().join("index-jar");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let jar = dir.join("fork-sources.jar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
    let mut liste = Vec::new();
    fichiers(&fork, "", &mut liste);
    for (nom, chemin) in liste {
        zip.start_file(nom, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&std::fs::read(chemin).unwrap()).unwrap();
    }
    zip.finish().unwrap();

    let depuis_dossier = Index::construire(&sources::lire(&fork).unwrap(), Origine::Fork).unwrap();
    let depuis_jar = Index::construire(&sources::lire(&jar).unwrap(), Origine::Fork).unwrap();
    assert!(depuis_dossier.types.len() >= 8);
    assert_eq!(depuis_dossier, depuis_jar);
}
