# Carte du code — gwt-fork-linter
Format : une ligne par fichier ou dossier : `chemin` — rôle (REQ concernées).

- `Cargo.toml` — crate, dépendances (DEC-001), profils de compilation
- `.config/nextest.toml` — timeouts des tests
- `src/main.rs` — point d'entrée du binaire : indexe le fork et les `--lib` via le cache, analyse le projet, écrit le rapport texte ou JSON et sort avec son code retour (REQ-002, REQ-003, REQ-012, REQ-013, REQ-014)
- `src/cli.rs` — options de la ligne de commande, erreurs d'usage en code 2 (REQ-014)
- `tests/cli.rs` — tests d'intégration de la ligne de commande (REQ-014)
- `src/sources.rs` — lecture des `.java` et `.gwt.xml` d'un dossier ou d'un jar, fichiers non UTF-8 signalés (REQ-001, REQ-004)
- `src/gwtxml.rs` — lecture des `.gwt.xml` (inherits, source, super-source, filtres Ant), paquet d'un module, `est_client` (REQ-001, REQ-004)
- `tests/fork.rs` — intégration : `--fork` absent, vide ou sans Java → code 2 (REQ-001)
- `tests/fixtures/mini-fork/` — mini fork synthétique (super-source java.*, source com.google.gwt avec types imbriqués, génériques et varargs, classe hors chemin client) (REQ-001)
- `src/lib.rs` — bibliothèque : modules cache, sources, gwtxml, declarations, index, partagés par le binaire et les tests (REQ-001)
- `src/declarations.rs` — extraction tree-sitter des types d'un fichier Java, noms de types effacés et résolus (REQ-001)
- `src/index.rs` — modèle sérialisable de l'index, construction depuis une source, fusion, recherche par nom qualifié, indication client, noms des modules GWT, recherche de méthode (arité, varargs) ou de champ dans un type et ses parents (Object, Enum, values/valueOf implicites ; trouvé, absent ou incertain), type de retour commun d'un appel et type d'un champ (variables de type écartées) recherche de méthode par signature effacée ou de constructeur (types non résolus tolérés) (REQ-001, REQ-004, REQ-007, REQ-008, REQ-009, REQ-011)
- `tests/index.rs` — intégration : jar de sources et dossier donnent le même index (REQ-001)
- `src/cache.rs` — cache JSON de l'index par source (empreinte chemin/taille/date + version), dossier du cache, `charger` (REQ-002, REQ-003)
- `tests/cache.rs` — intégration : cache lu/regénéré, `--lib` dossier et jar, `--lib` absent (REQ-002, REQ-003)
- `src/projet.rs` — analyse du projet : index du projet, fichiers clients, vérifications en parallèle (rayon), avertissements `module-introuvable` et `fichier-non-analysable`, limitation aux fichiers donnés, `ContexteFichier::diagnostic` (REQ-004, REQ-014, REQ-015)
- `src/rapport.rs` — diagnostics, identifiants de règles, tri, sortie texte et JSON, code retour ; test sans réseau ni JVM (REQ-012, REQ-013, REQ-014)
- `tests/rapport.rs` — intégration : rapport texte et JSON, codes retour, fichiers ciblés, non analysable (REQ-004, REQ-012, REQ-013, REQ-014, REQ-015)
- `tests/fixtures/projets/avertissements/` — petit projet GWT avec module hérité absent et fichier à erreur de syntaxe (REQ-004, REQ-015)
- `src/verif/mod.rs` — parcours commun de l'arbre d'un fichier client : saute commentaires, chaînes, annotations et éléments `@GwtIncompatible`, tient la pile des portées (REQ-005, REQ-010, REQ-011)
- `src/verif/portee.rs` — résolution d'un nom de type (imports, imbriqués hérités, paquet, java.lang, paramètres de type, noms qualifiés) : trouvé, absent ou incertain (REQ-005, REQ-006)
- `src/verif/receveurs.rs` — type sûr d'une expression receveur (variable, paramètre, champ selon la portée Java, `this`, `super`, chaîne littérale, maillons d'appel ou de champ au retour sûr) ; tests unitaires (REQ-008)
- `src/verif/types.rs` — règles `type-indisponible` et `type-non-client`, imports sous `@GwtIncompatible` ignorés (REQ-001, REQ-003, REQ-004, REQ-005, REQ-006, REQ-010)
- `src/verif/membres.rs` — règles `methode-absente`, `champ-absent`, `arite-methode` sur `Type.m(…)`, `Type.CHAMP`, `import static` et receveurs sûrs ; tests unitaires (REQ-007, REQ-008, REQ-009)
- `src/verif/jsni.rs` — règles `jsni-type-introuvable`, `jsni-membre-absent`, `jsni-signature-invalide`, `jsni-arite` et `type-non-client` sur les références `@type::membre(sig)(args)` des blocs JSNI des méthodes `native` ; tests unitaires (REQ-011)
- `tests/types.rs` — intégration : types absents ou hors client par le binaire, code retour 1 en texte et JSON, `--lib`, super-source du projet (REQ-001, REQ-003, REQ-004, REQ-006, REQ-012, REQ-013)
