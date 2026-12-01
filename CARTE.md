# Carte du code — gwt-fork-linter
Format : une ligne par fichier ou dossier : `chemin` — rôle (REQ concernées).

- `Cargo.toml` — crate, dépendances (DEC-001), profils de compilation
- `.config/nextest.toml` — timeouts des tests
- `src/main.rs` — point d'entrée du binaire : indexe le fork et les `--lib` via le cache (REQ-002, REQ-003)
- `src/cli.rs` — options de la ligne de commande, erreurs d'usage en code 2 (REQ-014)
- `tests/cli.rs` — tests d'intégration de la ligne de commande (REQ-014)
- `src/sources.rs` — lecture des `.java` et `.gwt.xml` d'un dossier ou d'un jar, fichiers non UTF-8 signalés (REQ-001, REQ-004)
- `src/gwtxml.rs` — lecture des `.gwt.xml` (inherits, source, super-source, filtres Ant), paquet d'un module, `est_client` (REQ-001, REQ-004)
- `tests/fork.rs` — intégration : `--fork` absent, vide ou sans Java → code 2 (REQ-001)
- `tests/fixtures/mini-fork/` — mini fork synthétique (super-source java.*, source com.google.gwt avec types imbriqués, génériques et varargs, classe hors chemin client) (REQ-001)
- `src/lib.rs` — bibliothèque : modules cache, sources, gwtxml, declarations, index, partagés par le binaire et les tests (REQ-001)
- `src/declarations.rs` — extraction tree-sitter des types d'un fichier Java, noms de types effacés et résolus (REQ-001)
- `src/index.rs` — modèle sérialisable de l'index, construction depuis une source, fusion, recherche par nom qualifié, indication client (REQ-001)
- `tests/index.rs` — intégration : jar de sources et dossier donnent le même index (REQ-001)
- `src/cache.rs` — cache JSON de l'index par source (empreinte chemin/taille/date + version), dossier du cache, `charger` (REQ-002, REQ-003)
- `tests/cache.rs` — intégration : cache lu/regénéré, `--lib` dossier et jar, `--lib` absent (REQ-002, REQ-003)
