#![allow(non_snake_case)]

mod commun;

use commun::ecrire;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAUTIF: &str =
    "package com.lib.client;\n\nimport java.lang.reflect.Method;\n\npublic class Outil {}\n";

/// Dossier neuf avec fork, projet dont le module d'entrée hérite `com.lib.Lib`, et la
/// bibliothèque `lib` : un fichier client fautif, un sain, un hors chemin client et un module non hérité.
fn base(nom: &str) -> PathBuf {
    let racine = std::env::temp_dir().join(format!("libs-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    let mini = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    commun::copier(&mini, &racine.join("fork"));
    let module = |herite: &str, extra: &str| {
        format!("<module>\n{herite}<source path=\"{extra}\"/>\n</module>\n")
    };
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        "<module>\n<inherits name=\"com.lib.Lib\"/>\n<source path=\"client\"/>\n<entry-point class=\"com.acme.client.App\"/>\n</module>\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    ecrire(&racine, "lib/com/lib/Lib.gwt.xml", &module("", "client"));
    ecrire(&racine, "lib/com/lib/client/Outil.java", FAUTIF);
    ecrire(
        &racine,
        "lib/com/lib/client/Ok.java",
        "package com.lib.client;\n\npublic class Ok {}\n",
    );
    ecrire(
        &racine,
        "lib/com/lib/serveur/Hors.java",
        &FAUTIF.replace("client", "serveur").replace("Outil", "Hors"),
    );
    ecrire(&racine, "lib/com/lib/Autre.gwt.xml", &module("", "autre"));
    ecrire(
        &racine,
        "lib/com/lib/autre/Autre.java",
        &FAUTIF.replace("client", "autre").replace("Outil", "Autre"),
    );
    racine
}

fn lancer(racine: &Path, lib: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(racine.join("fork"))
        .arg("--lib")
        .arg(lib)
        .arg("--cache-dir")
        .arg(racine.join("cache"))
        .arg("--project")
        .arg(racine.join("projet"))
        .args(args)
        .output()
        .unwrap()
}

fn texte(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

/// Fabrique `libs/foo.jar` à partir du dossier `lib`.
fn jar(racine: &Path) -> PathBuf {
    let jar = racine.join("libs/foo.jar");
    commun::fabriquer_jar(&racine.join("lib"), &jar);
    jar
}

#[test]
fn REQ024_AC1_AC2_AC3_AC4_dossier_avertissement_puis_strict() {
    let racine = base("dossier");
    let lib = racine.join("lib");
    let o = lancer(&racine, &lib, &["--verifier-libs"]);
    let attendu = format!(
        "{}/com/lib/client/Outil.java:3:8: avertissement [type-indisponible] type indisponible côté client : java.lang.reflect.Method\n0 erreur(s), 1 avertissement(s)\n",
        lib.display()
    );
    assert_eq!(texte(&o), attendu);
    assert_eq!(o.status.code(), Some(0));

    let o = lancer(&racine, &lib, &["--verifier-libs", "--libs-strictes"]);
    assert_eq!(
        texte(&o),
        attendu.replace("avertissement [", "erreur [").replace(
            "0 erreur(s), 1 avertissement(s)",
            "1 erreur(s), 0 avertissement(s)"
        )
    );
    assert_eq!(o.status.code(), Some(1));

    let o = lancer(&racine, &lib, &["--verifier-libs", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["avertissements"], 1);
    assert_eq!(
        v["diagnostics"][0]["fichier"],
        format!("{}/com/lib/client/Outil.java", lib.display()).as_str()
    );
    assert_eq!(v["diagnostics"][0]["niveau"], "avertissement");

    // slash final de la bibliothèque retiré dans le chemin affiché
    let avec_slash = PathBuf::from(format!("{}/", lib.display()));
    let o = lancer(&racine, &avec_slash, &["--verifier-libs"]);
    assert_eq!(texte(&o), attendu);
}

#[test]
fn REQ024_AC3_AC4_jar_en_texte_et_json() {
    let racine = base("jar");
    let jar = jar(&racine);
    let o = lancer(&racine, &jar, &["--verifier-libs", "--libs-strictes"]);
    let chemin = format!("{}!/com/lib/client/Outil.java", jar.display());
    let t = texte(&o);
    assert!(
        t.starts_with(&format!("{chemin}:3:8: erreur [type-indisponible]")),
        "{t}"
    );
    assert!(t.ends_with("1 erreur(s), 0 avertissement(s)\n"), "{t}");
    assert!(!t.contains("Hors.java") && !t.contains("Autre.java"), "{t}");
    assert_eq!(o.status.code(), Some(1));

    let o = lancer(&racine, &jar, &["--verifier-libs", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["erreurs"], 0);
    assert_eq!(v["avertissements"], 1);
    assert_eq!(v["diagnostics"][0]["fichier"], chemin.as_str());
    assert_eq!(v["diagnostics"][0]["niveau"], "avertissement");
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn REQ024_AC5_le_fork_n_est_jamais_verifie() {
    let racine = base("fork");
    ecrire(
        &racine,
        "fork/com/google/gwt/xml/XML.gwt.xml",
        "<module><source path=\"client\"/></module>",
    );
    ecrire(
        &racine,
        "fork/com/google/gwt/xml/client/Fautif.java",
        "package com.google.gwt.xml.client;\n\nimport java.lang.reflect.Method;\n\npublic class Fautif {}\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        "<module>\n<inherits name=\"com.lib.Lib\"/>\n<inherits name=\"com.google.gwt.xml.XML\"/>\n<source path=\"client\"/>\n<entry-point class=\"com.acme.client.App\"/>\n</module>\n",
    );
    let o = lancer(&racine, &racine.join("lib"), &["--verifier-libs"]);
    let t = texte(&o);
    assert!(t.contains("Outil.java"), "{t}");
    assert!(!t.contains("Fautif"), "{t}");
    assert!(t.ends_with("0 erreur(s), 1 avertissement(s)\n"), "{t}");
}

#[test]
fn REQ024_AC6_sans_verifier_libs_rien_ne_change() {
    let racine = base("sans");
    let lib = racine.join("lib");
    let rien = "0 erreur(s), 0 avertissement(s)\n";
    for args in [&[][..], &["--libs-strictes"][..]] {
        let o = lancer(&racine, &lib, args);
        assert_eq!(texte(&o), rien);
        assert_eq!(o.status.code(), Some(0));
    }
}

#[test]
fn REQ024_AC7_liste_de_fichiers_sans_les_bibliotheques() {
    let racine = base("fichiers");
    let app = racine.join("projet/com/acme/client/App.java");
    let o = lancer(
        &racine,
        &racine.join("lib"),
        &["--verifier-libs", app.to_str().unwrap()],
    );
    assert_eq!(texte(&o), "0 erreur(s), 0 avertissement(s)\n");
    assert_eq!(o.status.code(), Some(0));
}
