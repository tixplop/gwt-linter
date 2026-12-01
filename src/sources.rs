//! Lecture des fichiers `.java` et `.gwt.xml` d'un dossier ou d'un jar.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Un fichier lu : chemin relatif (séparateur `/`) et texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fichier {
    pub chemin: String,
    pub texte: String,
}

/// Contenu d'une source ; `illisibles` liste les fichiers non UTF-8.
#[derive(Debug, Default)]
pub struct Contenu {
    pub fichiers: Vec<Fichier>,
    pub illisibles: Vec<String>,
}

impl Contenu {
    pub fn a_du_java(&self) -> bool {
        self.fichiers.iter().any(|f| f.chemin.ends_with(".java"))
    }

    fn ajouter(&mut self, chemin: String, octets: Vec<u8>) {
        match String::from_utf8(octets) {
            Ok(texte) => self.fichiers.push(Fichier { chemin, texte }),
            Err(_) => self.illisibles.push(chemin),
        }
    }
}

fn utile(chemin: &str) -> bool {
    chemin.ends_with(".java") || chemin.ends_with(".gwt.xml")
}

/// Lit un dossier, ou un jar si `chemin` est un fichier.
pub fn lire(chemin: &Path) -> Result<Contenu, String> {
    let mut contenu = Contenu::default();
    if chemin.is_dir() {
        for (relatif, reel) in fichiers_utiles(chemin)? {
            let octets = fs::read(&reel)
                .map_err(|e| format!("lecture de {} impossible : {e}", reel.display()))?;
            contenu.ajouter(relatif, octets);
        }
    } else if chemin.is_file() {
        lire_jar(chemin, &mut contenu)?;
    } else {
        return Err(format!("introuvable : {}", chemin.display()));
    }
    contenu.fichiers.sort_by(|a, b| a.chemin.cmp(&b.chemin));
    contenu.illisibles.sort();
    Ok(contenu)
}

/// Fichiers utiles d'un dossier (récursif, sans dossiers cachés ni `target`) : (chemin relatif, chemin réel).
pub fn fichiers_utiles(dossier: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut sortie = Vec::new();
    parcourir(dossier, "", &mut sortie)?;
    Ok(sortie)
}

fn parcourir(
    dossier: &Path,
    prefixe: &str,
    sortie: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let erreur = |e: std::io::Error| format!("lecture de {} impossible : {e}", dossier.display());
    for entree in fs::read_dir(dossier).map_err(erreur)? {
        let entree = entree.map_err(erreur)?;
        let nom = entree.file_name().to_string_lossy().into_owned();
        let relatif = format!("{prefixe}{nom}");
        let chemin = entree.path();
        if chemin.is_dir() {
            if !nom.starts_with('.') && nom != "target" {
                parcourir(&chemin, &format!("{relatif}/"), sortie)?;
            }
        } else if utile(&relatif) {
            sortie.push((relatif, chemin));
        }
    }
    Ok(())
}

fn lire_jar(chemin: &Path, contenu: &mut Contenu) -> Result<(), String> {
    let erreur = |e: String| format!("jar illisible {} : {e}", chemin.display());
    let fichier = fs::File::open(chemin).map_err(|e| erreur(e.to_string()))?;
    let mut jar = zip::ZipArchive::new(fichier).map_err(|e| erreur(e.to_string()))?;
    for i in 0..jar.len() {
        let mut entree = jar.by_index(i).map_err(|e| erreur(e.to_string()))?;
        let nom = entree
            .name()
            .map_err(|e| erreur(e.to_string()))?
            .into_owned();
        if entree.is_dir() || !utile(&nom) {
            continue;
        }
        let mut octets = Vec::new();
        entree
            .read_to_end(&mut octets)
            .map_err(|e| erreur(e.to_string()))?;
        contenu.ajouter(nom, octets);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sources-{nom}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn dossier_filtre_et_non_utf8() {
        let d = dossier("dossier");
        for sous in ["a", ".cache", "target"] {
            fs::create_dir_all(d.join(sous)).unwrap();
            fs::write(d.join(sous).join("X.java"), "class X {}").unwrap();
        }
        fs::write(d.join("a/M.gwt.xml"), "<module/>").unwrap();
        fs::write(d.join("a/notes.txt"), "x").unwrap();
        fs::write(d.join("a/Bad.java"), [0xff, 0xfe, 0x41]).unwrap();
        let c = lire(&d).unwrap();
        let chemins: Vec<_> = c.fichiers.iter().map(|f| f.chemin.as_str()).collect();
        assert_eq!(chemins, ["a/M.gwt.xml", "a/X.java"]);
        assert_eq!(c.illisibles, ["a/Bad.java"]);
        assert!(c.a_du_java());
    }

    #[test]
    fn absent_est_une_erreur() {
        assert!(lire(&dossier("absent").join("rien")).is_err());
    }
}
