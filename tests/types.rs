#![allow(non_snake_case)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MODULE: &str = "<module>\n  <inherits name=\"com.google.gwt.user.User\"/>\n  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n</module>\n";

fn ecrire(racine: &Path, chemin: &str, texte: &str) {
    let f = racine.join(chemin);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, texte).unwrap();
}

/// Dossier neuf du test, avec un projet `projet/` (module `com.acme.App`).
fn projet(nom: &str, module: &str) -> PathBuf {
    let racine = std::env::temp_dir().join(format!("types-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    ecrire(&racine, "projet/com/acme/App.gwt.xml", module);
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    racine
}

fn lancer(racine: &Path, args: &[&str]) -> Output {
    let fork = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(fork)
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

#[test]
fn REQ001_AC5_aucune_api_codee_en_dur() {
    let racine = projet("integer", MODULE);
    ecrire(
        &racine,
        "projet/com/acme/client/Vue.java",
        "package com.acme.client;\n\npublic class Vue {\n    int max = Integer.MAX_VALUE;\n}\n",
    );
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/client/Vue.java:4:15: erreur [type-indisponible] type indisponible côté client : Integer\n1 erreur(s), 0 avertissement(s)\n"
    );
    // Code retour 1 par le binaire, en texte (REQ012_AC2) puis en JSON (REQ013_AC2).
    assert_eq!(o.status.code(), Some(1));
    let j = lancer(&racine, &["--format", "json"]);
    assert_eq!(j.status.code(), Some(1));
    let json = texte(&j);
    assert!(json.contains("\"regle\":\"type-indisponible\""), "{json}");
    assert!(json.contains("\"erreurs\":1"), "{json}");
}

#[test]
fn REQ004_AC1_REQ006_AC1_chemin_client_et_type_non_client() {
    let racine = projet("client", MODULE);
    let import = "import java.lang.reflect.Method;\n";
    ecrire(
        &racine,
        "projet/com/acme/client/Vue.java",
        &format!(
            "package com.acme.client;\n{import}import com.acme.server.Dao;\n\npublic class Vue {{\n    com.acme.server.Dao dao;\n}}\n"
        ),
    );
    ecrire(
        &racine,
        "projet/com/acme/server/Dao.java",
        &format!("package com.acme.server;\n{import}\npublic class Dao {{}}\n"),
    );
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/client/Vue.java:2:8: erreur [type-indisponible] type indisponible côté client : java.lang.reflect.Method\n\
         com/acme/client/Vue.java:3:8: erreur [type-non-client] type non client : com.acme.server.Dao\n\
         com/acme/client/Vue.java:6:5: erreur [type-non-client] type non client : com.acme.server.Dao\n\
         3 erreur(s), 0 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn REQ004_AC4_super_source_du_projet_verifiee_et_connue() {
    let module = "<module>\n  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n  <super-source path=\"emul\"/>\n</module>\n";
    let racine = projet("super", module);
    ecrire(
        &racine,
        "projet/com/acme/emul/java/util/Truc.java",
        "package java.util;\n\nimport java.lang.reflect.Method;\n\npublic class Truc {}\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/client/Vue.java",
        "package com.acme.client;\n\nimport java.util.Truc;\n\npublic class Vue {\n    Truc t;\n}\n",
    );
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/emul/java/util/Truc.java:3:8: erreur [type-indisponible] type indisponible côté client : java.lang.reflect.Method\n\
         1 erreur(s), 0 avertissement(s)\n"
    );
}

#[test]
fn REQ003_AC2_type_de_bibliotheque_sous_chemin_client() {
    let module = MODULE.replace("</module>", "  <inherits name=\"com.lib.Lib\"/>\n</module>");
    let racine = projet("lib", &module);
    ecrire(
        &racine,
        "projet/com/acme/client/Vue.java",
        "package com.acme.client;\n\nimport com.lib.client.Gadget;\n\npublic class Vue {\n    Gadget g;\n}\n",
    );
    ecrire(
        &racine,
        "lib/com/lib/Lib.gwt.xml",
        "<module><source path=\"client\"/></module>",
    );
    ecrire(
        &racine,
        "lib/com/lib/client/Gadget.java",
        "package com.lib.client;\n\npublic class Gadget {}\n",
    );
    let sans = lancer(&racine, &[]);
    assert_eq!(sans.status.code(), Some(1));
    assert!(
        texte(&sans)
            .contains("[type-indisponible] type indisponible côté client : com.lib.client.Gadget"),
        "{}",
        texte(&sans)
    );
    let lib = racine.join("lib");
    let avec = lancer(&racine, &["--lib", lib.to_str().unwrap()]);
    assert_eq!(texte(&avec), "0 erreur(s), 0 avertissement(s)\n");
    assert_eq!(avec.status.code(), Some(0));
}
