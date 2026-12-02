#![allow(non_snake_case)]

mod commun;

use gwt_fork_linter::index::{Index, Origine};
use gwt_fork_linter::sources;
use std::path::PathBuf;

#[test]
fn REQ001_AC2_jar_identique_au_dossier() {
    let fork = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    let dir = std::env::temp_dir().join("index-jar");
    let _ = std::fs::remove_dir_all(&dir);
    let jar = dir.join("fork-sources.jar");
    commun::fabriquer_jar(&fork, &jar);

    let depuis_dossier = Index::construire(&sources::lire(&fork).unwrap(), Origine::Fork).unwrap();
    let depuis_jar = Index::construire(&sources::lire(&jar).unwrap(), Origine::Fork).unwrap();
    assert!(depuis_dossier.types.len() >= 8);
    assert_eq!(depuis_dossier, depuis_jar);
    assert!(
        depuis_dossier
            .types
            .values()
            .any(|t| !t.references.is_empty())
    );
}
