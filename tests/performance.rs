#![allow(non_snake_case)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

const FICHIERS: usize = 3000;
const METHODES: usize = 12;

/// Une classe cliente d'une centaine de lignes qui utilise le mini fork.
fn classe(n: usize) -> String {
    let mut s = format!(
        "package com.acme.client;\n\nimport com.google.gwt.user.client.Window;\nimport java.util.List;\n\n/** Classe générée {n}. */\npublic class Vue{n} {{\n    private String titre = \"vue {n}\";\n    private List<String> items;\n    private Runnable action;\n\n"
    );
    for m in 0..METHODES {
        write!(
            s,
            "    public int methode{m}(String texte) {{\n        // calcul\n        int taille = texte.length();\n        if (items != null) {{\n            taille += items.size();\n        }}\n        Window.alert(titre);\n        if (action != null) {{\n            action.run();\n        }}\n        return taille + {m};\n    }}\n\n"
        )
        .unwrap();
    }
    s.push_str("}\n");
    s
}

fn lancer(fork: &Path, projet: &Path, cache: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(cache)
        .arg("--project")
        .arg(projet)
        .output()
        .unwrap()
}

#[test]
fn REQ016_AC1_cinq_cent_mille_lignes_en_moins_de_sept_secondes() {
    let racine = std::env::temp_dir().join("performance-500k");
    let _ = std::fs::remove_dir_all(&racine);
    let projet = racine.join("projet");
    let client = projet.join("com/acme/client");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(
        projet.join("com/acme/App.gwt.xml"),
        "<module>\n  <inherits name=\"com.google.gwt.user.User\"/>\n  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n</module>\n",
    )
    .unwrap();
    std::fs::write(
        client.join("App.java"),
        "package com.acme.client;\n\npublic class App {}\n",
    )
    .unwrap();
    let mut lignes = 0;
    for n in 0..FICHIERS {
        let texte = classe(n);
        lignes += texte.lines().count();
        std::fs::write(client.join(format!("Vue{n}.java")), texte).unwrap();
    }
    assert!(lignes >= 500_000, "seulement {lignes} lignes");

    let fork = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    let cache = racine.join("cache");
    // Construit le cache du fork (projet vide).
    let vide = racine.join("vide");
    std::fs::create_dir_all(&vide).unwrap();
    assert_eq!(lancer(&fork, &vide, &cache).status.code(), Some(0));

    let debut = Instant::now();
    let o = lancer(&fork, &projet, &cache);
    let duree = debut.elapsed();
    let _ = std::fs::remove_dir_all(&racine);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
            .chars()
            .take(800)
            .collect::<String>()
    );
    assert!(
        duree.as_secs_f64() < 7.0,
        "durée : {duree:?} pour {lignes} lignes"
    );
}
