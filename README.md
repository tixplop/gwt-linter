# gwt-fork-linter

Vérifie le code client d'un projet GWT contre un fork de GWT (sources de l'émulation JRE et des classes `com.google.gwt…`), sans JVM ni réseau. Il signale les types, méthodes, champs et références JSNI que le fork n'offre pas, avant la compilation GWT.

## Installation

### Script d'installation

```
curl -fsSL https://raw.githubusercontent.com/tixplop/gwt-linter/master/install.sh | sh
```

Le script installe la dernière release (Linux x86_64) dans `~/.local/bin`, après avoir vérifié sa somme de contrôle. Deux variables l'adaptent :

- `GWT_FORK_LINTER_VERSION` : version à installer (par exemple `v0.3.0`) au lieu de la dernière.
- `GWT_FORK_LINTER_INSTALL_DIR` : dossier d'installation (créé s'il manque) au lieu de `~/.local/bin`.

### Binaire Linux (page Releases)

Sur la page Releases du dépôt GitHub, téléchargez `gwt-fork-linter-<version>-x86_64-linux.tar.gz` (Linux x86_64, binaire statique) et son fichier `.sha256`, puis :

```
sha256sum -c gwt-fork-linter-<version>-x86_64-linux.tar.gz.sha256
tar xzf gwt-fork-linter-<version>-x86_64-linux.tar.gz
cp gwt-fork-linter-<version>-x86_64-linux/gwt-fork-linter ~/.local/bin/
```

Le dossier de destination doit être dans le `PATH`.

### Depuis les sources

```
cargo install --path .
```

## Publier une version

Pousser un tag `v<version>`, égal à la version de `Cargo.toml` : le workflow GitHub construit le binaire et publie l'archive dans la release.

```
git tag v<version>
git push origin v<version>
```

## Usage

```
gwt-fork-linter --fork <dossier-ou-jar> [--lib <dossier-ou-jar>]… [--project <dossier>]
                [--gwt-version <version>] [--module <nom>]… [--verifier-libs] [--libs-strictes] [--format text|json] [--cache-dir <dossier>] [--verbose] [fichiers…]
```

- `--fork` (obligatoire) : dossier ou jar de sources du fork GWT.
- `--lib` : source de référence supplémentaire (dossier ou jar), répétable.
- `--project` : dossier du projet (défaut : dossier courant).
- `--gwt-version` : version de GWT du fork (`2.8.2`, `2.11.0-acme`…), d'où le niveau Java accepté : 2.8 → Java 8 ; 2.9 à 2.11 → Java 11 ; 2.12 et plus → Java 17. Sans l'option, le niveau est le plus grand `JAVA<n>` de l'enum `com.google.gwt.dev.util.arg.SourceLevel` si le fork la contient ; sinon il est inconnu. Version illisible ou inférieure à 2.8 : code 2.
- `--module` : module de départ (nom qualifié, `com.acme.App`) à la place de ceux qui déclarent un `<entry-point>` ; répétable, sans défaut. Peut nommer un module du projet, du fork ou d'une bibliothèque ; un nom inconnu : `erreur : module introuvable : <nom>`, code 2.
- `--verifier-libs` : vérifie aussi le code client des `--lib` : les fichiers Java sous un chemin client d'un module atteint passent les mêmes vérifications que le projet. Le fork n'est jamais vérifié ; sans effet si des fichiers sont donnés. Le chemin affiché est `<lib tel que donné>!/<chemin interne>` pour un jar (`libs/foo.jar!/com/foo/client/A.java`) et `<lib>/<chemin interne>` pour un dossier. Ces diagnostics sont des avertissements, quelle que soit la règle. Les sources des bibliothèques sont relues à chaque lancement.
- `--libs-strictes` : avec `--verifier-libs`, ces diagnostics sont des erreurs (code retour 1). Sans effet seul.
- `--format` : `text` (défaut) ou `json`.
- `--cache-dir` : dossier du cache de l'index.
- `--verbose` : détails sur la progression.
- `fichiers` : si donnés, seuls ces fichiers sont vérifiés (défaut : tout le code client).

L'aide complète en français (options, exemples, codes retour, règles) s'affiche avec `gwt-fork-linter --help`.

Exemple :

```
gwt-fork-linter --fork ~/gwt-fork/src --lib libs/gwt-extra-sources.jar --project .
```

### Hook pre-commit

```yaml
repos:
  - repo: local
    hooks:
      - id: gwt-fork-linter
        name: gwt-fork-linter
        entry: gwt-fork-linter --fork /chemin/vers/gwt-fork
        language: system
        files: \.java$
```

pre-commit ajoute les fichiers modifiés à la fin de la commande : seuls ceux-ci sont vérifiés.

### Maven (`exec-maven-plugin`)

```xml
<plugin>
  <groupId>org.codehaus.mojo</groupId>
  <artifactId>exec-maven-plugin</artifactId>
  <version>3.1.0</version>
  <executions>
    <execution>
      <id>gwt-fork-linter</id>
      <phase>validate</phase>
      <goals><goal>exec</goal></goals>
      <configuration>
        <executable>gwt-fork-linter</executable>
        <arguments>
          <argument>--fork</argument>
          <argument>${gwt.fork.sources}</argument>
          <argument>--project</argument>
          <argument>${project.basedir}</argument>
        </arguments>
      </configuration>
    </execution>
  </executions>
</plugin>
```

Le build échoue si le code retour est 1.

## Rapport

### Texte (défaut)

Une ligne par diagnostic, triée, puis un résumé :

```
src/com/acme/client/App.java:12:5: erreur [type-indisponible] type indisponible côté client : java.io.File
1 erreur(s), 0 avertissement(s)
```

Format : `fichier:ligne:colonne: niveau [règle] message`.

### JSON (`--format json`)

```json
{"diagnostics":[{"fichier":"src/com/acme/client/App.java","ligne":12,"colonne":5,"niveau":"erreur","regle":"type-indisponible","message":"type indisponible côté client : java.io.File"}],"erreurs":1,"avertissements":0}
```

`niveau` vaut `erreur` ou `avertissement`.

## Règles

Erreurs :

- `syntaxe-invalide` : erreur de syntaxe (la première de chaque fichier ; le reste du fichier est vérifié) ; code retour 1.
- `type-indisponible` : type absent du fork et des `--lib`.
- `type-non-client` : type connu mais hors des chemins client des modules GWT.
- `dependance-non-client` : type client du projet ou d'une `--lib` dont le fichier référence un type hors des chemins client, directement ou de proche en proche (chaîne la plus courte, puis ordre alphabétique) ; signalée sur la référence au premier type de la chaîne. Les références d'un type du fork ne sont pas suivies, et les fichiers des bibliothèques vérifiés par `--verifier-libs` ne déclenchent pas cette règle. Exemple : `com/acme/client/A.java:3:8: erreur [dependance-non-client] dépendance non client : com.acme.client.A → com.acme.client.B → com.acme.server.Dao`.
- `methode-absente` : méthode absente du type.
- `champ-absent` : champ absent du type.
- `arite-methode` : aucune méthode du type n'accepte ce nombre d'arguments.
- `langage-non-supporte` : construction du langage Java que le fork n'accepte pas (voir ci-dessous) ; inactive si le niveau Java du fork est inconnu.
- `jsni-type-introuvable`, `jsni-membre-absent`, `jsni-signature-invalide`, `jsni-arite` : mêmes contrôles sur les références `@type::membre(sig)(args)` des blocs JSNI.

Avertissements (ne changent pas le code retour) :

- `module-introuvable` : module hérité absent.
- `fichier-non-analysable` : fichier non UTF-8.
- `aucun-module-entree` : aucun module du projet ne déclare d'`<entry-point>` : tous les modules comptent comme code client (fichier `.`, ligne 1) ; non émis si des fichiers sont donnés.
- `source-vide` : un `<source path="…"/>` ou `<super-source path="…"/>` d'un `.gwt.xml` du projet ne couvre aucun fichier `.java` du projet, filtres `include` / `exclude` compris (message « chemin client vide : <path> », à la position de l'élément) ; non émis si des fichiers sont donnés. Le chemin `client` implicite n'est pas vérifié.
- `entry-point-introuvable` : la classe d'un `<entry-point>` d'un `.gwt.xml` du projet n'est pas déclarée dans le projet (« classe d'entrée introuvable : <classe> »), ou l'est hors des chemins client du module et des modules du projet qu'il hérite (« classe d'entrée hors chemin client : <classe> ») ; `$` se lit `.` ; position de l'élément ; non émis si des fichiers sont donnés.
- `heritage-cyclique` : un `<inherits>` d'un `.gwt.xml` du projet est sur un cycle d'héritage (message « héritage cyclique : A → B → A », plus court chemin qui revient au module) ; un `<inherits>` qui mène à un cycle sans en faire partie n'est pas signalé ; non émis si des fichiers sont donnés.

### Modules d'entrée et code client

Les modules d'entrée sont les modules du projet qui déclarent un `<entry-point class="…"/>`. Seuls les `source` et `super-source` des modules atteints (modules d'entrée, puis leurs `inherits` de proche en proche, dans le projet, le fork et les `--lib`) définissent le code client. Un type couvert seulement par un module non hérité (par exemple `com.google.gwt.xml.XML`) est signalé `type-non-client`, et les fichiers d'un module du projet non atteint ne sont pas vérifiés. Un cycle d'héritage est toléré. Sans module d'entrée, tous les modules comptent (mode à plat) et l'avertissement `aucun-module-entree` est émis.

### Constructions vérifiées par `langage-non-supporte`

Le niveau accepté vient de `--gwt-version` (GWT 2.8 → Java 8 ; 2.9 à 2.11 → Java 11 ; 2.12 et plus → Java 17) ou, à défaut, de l'enum `SourceLevel` du fork. Une construction est signalée si elle demande un niveau supérieur :

- Java 9 : méthode privée d'interface, variable existante dans `try (r)`, diamant sur classe anonyme.
- Java 10 : `var` pour une variable locale. Java 11 : `var` pour un paramètre de lambda.
- Java 14 : switch avec flèche, `yield`, plusieurs valeurs dans un `case`. Java 15 : bloc de texte.
- Java 16 : `record`, motif dans `instanceof`. Java 17 : classe scellée (`sealed`, `non-sealed`, `permits`).
- Java 21 : motif dans un switch, motif de record. Java 22 : variable anonyme `_`.

Rien n'est signalé dans un élément `@GwtIncompatible`, un commentaire ou une chaîne.

## Cache

L'index de chaque source (fork, chaque `--lib`) est stocké en JSON dans `$XDG_CACHE_HOME/gwt-fork-linter/`, sinon `~/.cache/gwt-fork-linter/`, ou dans `--cache-dir`. Il est regénéré si le chemin, la taille ou la date de modification d'un fichier de la source change, ou si la version de l'outil change. Un checkout neuf en CI regénère l'index sans erreur, sauf si la CI conserve le dossier de cache.

## Codes retour

- `0` : aucune erreur (les avertissements sont permis).
- `1` : au moins une erreur.
- `2` : usage incorrect, projet, fork ou `--lib` introuvable ou illisible.

## Ce qui n'est volontairement pas vérifié

Principe : zéro faux positif. Quand l'outil n'est pas sûr (type de receveur incertain, nom non résolu avec certitude, élément sous `@GwtIncompatible`, commentaires, chaînes, annotations), il ne dit rien. Seuls les cas certains sont signalés.

## Tests

```
cargo nextest run
```

Le test d'acceptation sur le vrai fork ne fait rien par défaut. Pour le lancer, donnez le chemin du fork (jamais versionné) :

```
GWT_FORK_REEL=/chemin/vers/le/fork cargo nextest run --test acceptation
```
