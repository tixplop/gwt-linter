# Carte du code — gwt-fork-linter
Format : une ligne par fichier ou dossier : `chemin` — rôle (REQ concernées).

- `Cargo.toml` — crate, dépendances (DEC-001), profils de compilation
- `.config/nextest.toml` — timeouts des tests
- `src/main.rs` — point d'entrée
- `src/cli.rs` — options de la ligne de commande, erreurs d'usage en code 2 (REQ-014)
- `tests/cli.rs` — tests d'intégration de la ligne de commande (REQ-014)
- `src/sources.rs` — lecture des `.java` et `.gwt.xml` d'un dossier ou d'un jar, fichiers non UTF-8 signalés (REQ-001, REQ-004)
- `src/gwtxml.rs` — lecture des `.gwt.xml` (inherits, source, super-source, filtres Ant), paquet d'un module, `est_client` (REQ-001, REQ-004)
- `tests/fork.rs` — intégration : `--fork` absent, vide ou sans Java → code 2 (REQ-001)
- `tests/fixtures/mini-fork/` — mini fork synthétique (super-source java.*, source com.google.gwt, classe hors chemin client) (REQ-001)
