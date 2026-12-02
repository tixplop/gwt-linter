#![allow(non_snake_case)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// Sans `GWT_FORK_REEL` (chemin du vrai fork, jamais versionné), ce test ne fait rien.
#[test]
fn REQ016_AC1_acceptation_sur_le_vrai_fork() {
    let Some(fork) = std::env::var_os("GWT_FORK_REEL").map(PathBuf::from) else {
        return;
    };
    let racine = std::env::temp_dir().join("acceptation-reel");
    let _ = std::fs::remove_dir_all(&racine);
    let client = racine.join("projet/com/acme/client");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(
        racine.join("projet/com/acme/App.gwt.xml"),
        "<module>\n  <inherits name=\"com.google.gwt.user.User\"/>\n  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n</module>\n",
    )
    .unwrap();
    std::fs::write(
        client.join("App.java"),
        "package com.acme.client;\n\npublic class App {}\n",
    )
    .unwrap();
    std::fs::write(
        client.join("Ok.java"),
        "package com.acme.client;\n\nimport java.util.List;\n\npublic class Ok {\n    int taille(List<String> l, String s) {\n        return l.size() + s.length();\n    }\n}\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(&fork)
        .arg("--cache-dir")
        .arg(Path::new(&racine).join("cache"))
        .arg("--project")
        .arg(racine.join("projet"))
        .output()
        .unwrap();
    let sortie = String::from_utf8_lossy(&o.stdout);
    assert_eq!(o.status.code(), Some(0), "{sortie}");
    assert!(sortie.contains("0 erreur(s)"), "{sortie}");
}
