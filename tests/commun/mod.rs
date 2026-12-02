//! Aides partagées par les tests d'intégration.

#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};

/// Copie récursivement le dossier `de` vers `vers`.
pub fn copier(de: &Path, vers: &Path) {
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

/// Écrit `texte` dans `racine/chemin`, en créant les dossiers.
pub fn ecrire(racine: &Path, chemin: &str, texte: &str) {
    let f = racine.join(chemin);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, texte).unwrap();
}

/// Fichiers d'un dossier (récursif) : (chemin relatif en `/`, chemin réel).
pub fn fichiers(dossier: &Path, prefixe: &str, sortie: &mut Vec<(String, PathBuf)>) {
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

/// Fabrique le jar `jar` avec les fichiers du dossier `source`.
pub fn fabriquer_jar(source: &Path, jar: &Path) {
    std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(jar).unwrap());
    let mut liste = Vec::new();
    fichiers(source, "", &mut liste);
    for (nom, chemin) in liste {
        zip.start_file(nom, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&std::fs::read(chemin).unwrap()).unwrap();
    }
    zip.finish().unwrap();
}
