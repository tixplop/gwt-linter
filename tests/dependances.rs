#![allow(non_snake_case)]

mod commun;

use commun::ecrire;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MODULE: &str = "<module>\n<source path=\"client\"/>\n<entry-point class=\"com.acme.client.App\"/>\n</module>\n";

/// Dossier neuf avec un projet `A` → `B` → `com.acme.server.Dao` (hors chemin client).
fn projet(nom: &str) -> PathBuf {
    let racine = std::env::temp_dir().join(format!("dependances-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    ecrire(&racine, "projet/com/acme/App.gwt.xml", MODULE);
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/server/Dao.java",
        "package com.acme.server;\n\npublic class Dao {}\n",
    );
    racine
}

fn lancer(racine: &Path, libs: &[&Path], args: &[&str]) -> Output {
    let fork = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    let mut c = Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"));
    c.arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(racine.join("cache"))
        .arg("--project")
        .arg(racine.join("projet"));
    for l in libs {
        c.arg("--lib").arg(l);
    }
    c.args(args).output().unwrap()
}

fn texte(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn REQ025_AC1_AC8_chaine_dans_le_projet_en_texte_et_json() {
    let racine = projet("projet");
    ecrire(
        &racine,
        "projet/com/acme/client/A.java",
        "package com.acme.client;\n\npublic class A {\n    B b;\n}\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/client/B.java",
        "package com.acme.client;\n\npublic class B {\n    com.acme.server.Dao d;\n}\n",
    );
    let o = lancer(&racine, &[], &[]);
    assert_eq!(
        texte(&o),
        "com/acme/client/A.java:4:5: erreur [dependance-non-client] dépendance non client : com.acme.client.A → com.acme.client.B → com.acme.server.Dao\n\
         com/acme/client/B.java:4:5: erreur [type-non-client] type non client : com.acme.server.Dao\n\
         2 erreur(s), 0 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(1));

    let o = lancer(&racine, &[], &["--format", "json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["erreurs"], 2);
    let d = &v["diagnostics"][0];
    assert_eq!(d["regle"], "dependance-non-client");
    assert_eq!(d["niveau"], "erreur");
    assert_eq!(d["fichier"], "com/acme/client/A.java");
    assert_eq!(o.status.code(), Some(1));
}

/// Bibliothèque `com.lib.Lib` : `Outil` → `Aide` → `com.lib.server.Base` (hors de ses chemins client).
fn avec_lib(nom: &str) -> (PathBuf, PathBuf) {
    let racine = projet(nom);
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &MODULE.replace("<source", "<inherits name=\"com.lib.Lib\"/>\n<source"),
    );
    ecrire(
        &racine,
        "projet/com/acme/client/A.java",
        "package com.acme.client;\n\nimport com.lib.client.Outil;\n\npublic class A {\n    Outil o;\n}\n",
    );
    let lib = racine.join("lib");
    ecrire(
        &racine,
        "lib/com/lib/Lib.gwt.xml",
        "<module><source path=\"client\"/></module>",
    );
    ecrire(
        &racine,
        "lib/com/lib/client/Outil.java",
        "package com.lib.client;\n\npublic class Outil {\n    Aide a;\n}\n",
    );
    ecrire(
        &racine,
        "lib/com/lib/client/Aide.java",
        "package com.lib.client;\n\npublic class Aide {\n    com.lib.server.Base b;\n}\n",
    );
    ecrire(
        &racine,
        "lib/com/lib/server/Base.java",
        "package com.lib.server;\n\npublic class Base {}\n",
    );
    (racine, lib)
}

#[test]
fn REQ025_AC2_AC8_chaine_a_travers_une_bibliotheque_sans_diagnostic_dans_ses_fichiers() {
    let (racine, lib) = avec_lib("lib");
    let attendu = "com/acme/client/A.java:3:8: erreur [dependance-non-client] dépendance non client : com.acme.client.A → com.lib.client.Outil → com.lib.client.Aide → com.lib.server.Base\n";
    let o = lancer(&racine, &[&lib], &[]);
    assert_eq!(
        texte(&o),
        format!("{attendu}1 erreur(s), 0 avertissement(s)\n")
    );
    assert_eq!(o.status.code(), Some(1));

    // `--verifier-libs` : la règle ne s'applique pas aux fichiers de la bibliothèque (`Aide` a
    // un `type-non-client` direct, `Outil` n'a rien).
    let o = lancer(&racine, &[&lib], &["--verifier-libs", "--libs-strictes"]);
    let t = texte(&o);
    assert!(t.contains(attendu), "{t}");
    assert!(!t.contains("Outil.java"), "{t}");
    assert!(t.contains("Aide.java:4:5: erreur [type-non-client]"), "{t}");
    assert_eq!(t.matches("dependance-non-client").count(), 1, "{t}");
}
