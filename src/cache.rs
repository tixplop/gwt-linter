//! Cache de l'index : un fichier JSON par source de référence (DEC-002).

use crate::index::{Index, Origine};
use crate::sources;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Format courant de l'index mis en cache.
const FORMAT: u32 = 3;

/// (chemin relatif, taille, date de modification en nanosecondes) d'un fichier.
type Empreinte = Vec<(String, u64, u64)>;

#[derive(Serialize, Deserialize)]
struct Entree {
    version: String,
    /// Format de l'index : à incrémenter à chaque changement de sa structure ou de sa construction.
    format: u32,
    empreinte: Empreinte,
    index: Index,
}

/// Dossier du cache : `--cache-dir`, sinon `$XDG_CACHE_HOME/gwt-fork-linter`, sinon `~/.cache/gwt-fork-linter`.
pub fn dossier_cache(
    option: Option<PathBuf>,
    xdg: Option<OsString>,
    home: Option<OsString>,
) -> PathBuf {
    if let Some(d) = option {
        return d;
    }
    match (xdg.filter(|x| !x.is_empty()), home) {
        (Some(x), _) => PathBuf::from(x).join("gwt-fork-linter"),
        (None, Some(h)) => PathBuf::from(h).join(".cache/gwt-fork-linter"),
        (None, None) => PathBuf::from(".cache/gwt-fork-linter"),
    }
}

/// Dossier du cache d'après l'environnement.
pub fn dossier_cache_env(option: Option<PathBuf>) -> PathBuf {
    dossier_cache(
        option,
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
    )
}

fn nanos(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64)
}

fn empreinte(source: &Path) -> Result<Empreinte, String> {
    let mut e = Vec::new();
    if source.is_dir() {
        for (relatif, reel) in sources::fichiers_utiles(source)? {
            let meta = fs::metadata(&reel).map_err(|x| format!("{} : {x}", reel.display()))?;
            e.push((relatif, meta.len(), nanos(&meta)));
        }
    } else if source.is_file() {
        let meta = fs::metadata(source).map_err(|x| format!("{} : {x}", source.display()))?;
        e.push((String::new(), meta.len(), nanos(&meta)));
    } else {
        return Err(format!("introuvable : {}", source.display()));
    }
    e.sort();
    Ok(e)
}

/// FNV-1a : stable d'une version de Rust à l'autre.
fn hachage(texte: &str) -> u64 {
    texte.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

fn lire_entree(fichier: &Path) -> Option<Entree> {
    serde_json::from_slice(&fs::read(fichier).ok()?).ok()
}

fn ecrire_entree(fichier: &Path, entree: &Entree) -> Result<(), String> {
    let erreur = |e: String| format!("écriture du cache impossible : {e}");
    let dossier = fichier.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dossier).map_err(|e| erreur(e.to_string()))?;
    let temporaire = fichier.with_extension(format!("tmp{}", std::process::id()));
    let json = serde_json::to_vec(entree).map_err(|e| erreur(e.to_string()))?;
    fs::write(&temporaire, json).map_err(|e| erreur(e.to_string()))?;
    fs::rename(&temporaire, fichier).map_err(|e| erreur(e.to_string()))
}

/// Index d'une source : lu depuis le cache si l'empreinte correspond, sinon construit et écrit.
pub fn charger(
    source: &Path,
    origine: Origine,
    cache: &Path,
    verbose: bool,
) -> Result<Index, String> {
    let empreinte = empreinte(source)?;
    let canonique = fs::canonicalize(source).map_err(|e| format!("{} : {e}", source.display()))?;
    let cle = format!("{origine:?}:{}", canonique.display());
    let fichier = cache.join(format!("{:016x}.json", hachage(&cle)));
    let version = env!("CARGO_PKG_VERSION");
    if let Some(e) = lire_entree(&fichier)
        && e.version == version
        && e.format == FORMAT
        && e.empreinte == empreinte
    {
        if verbose {
            eprintln!("index lu depuis le cache : {}", source.display());
        }
        return Ok(e.index);
    }
    let contenu = sources::lire(source)?;
    if !contenu.a_du_java() {
        return Err(format!("aucun fichier .java : {}", source.display()));
    }
    let index = Index::construire(&contenu, origine)?;
    if verbose {
        eprintln!("index regénéré : {}", source.display());
    }
    let entree = Entree {
        version: version.to_string(),
        format: FORMAT,
        empreinte,
        index,
    };
    ecrire_entree(&fichier, &entree)?;
    Ok(entree.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cache-{nom}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ002_AC4_dossier_du_cache() {
        let os = |s: &str| Some(OsString::from(s));
        assert_eq!(
            dossier_cache(Some("/c".into()), os("/x"), os("/h")),
            PathBuf::from("/c")
        );
        assert_eq!(
            dossier_cache(None, os("/x"), os("/h")),
            PathBuf::from("/x/gwt-fork-linter")
        );
        assert_eq!(
            dossier_cache(None, os(""), os("/h")),
            PathBuf::from("/h/.cache/gwt-fork-linter")
        );
        assert_eq!(
            dossier_cache(None, None, os("/h")),
            PathBuf::from("/h/.cache/gwt-fork-linter")
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ002_AC3_cache_illisible_ou_autre_version_regenere() {
        let d = dossier("illisible");
        let src = d.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("A.java"), "package p; public class A {}").unwrap();
        let cache = d.join("c");
        let attendu = charger(&src, Origine::Fork, &cache, false).unwrap();
        assert!(attendu.chercher("p.A").is_some());
        let fichier = fs::read_dir(&cache)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();

        fs::write(&fichier, "{ pas du json").unwrap();
        assert_eq!(
            charger(&src, Origine::Fork, &cache, false).unwrap(),
            attendu
        );
        let e = lire_entree(&fichier).expect("cache réécrit");
        assert_eq!(e.version, env!("CARGO_PKG_VERSION"));

        let autre = Entree {
            version: "0.0.0-autre".into(),
            format: FORMAT,
            empreinte: e.empreinte,
            index: Index::default(),
        };
        ecrire_entree(&fichier, &autre).unwrap();
        assert_eq!(
            charger(&src, Origine::Fork, &cache, false).unwrap(),
            attendu
        );
        assert_eq!(
            lire_entree(&fichier).unwrap().version,
            env!("CARGO_PKG_VERSION")
        );

        let ancien = Entree {
            version: env!("CARGO_PKG_VERSION").into(),
            format: FORMAT - 1,
            empreinte: lire_entree(&fichier).unwrap().empreinte,
            index: Index::default(),
        };
        ecrire_entree(&fichier, &ancien).unwrap();
        assert_eq!(
            charger(&src, Origine::Fork, &cache, false).unwrap(),
            attendu
        );
        assert_eq!(lire_entree(&fichier).unwrap().format, FORMAT);
    }
}
