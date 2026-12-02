#![allow(non_snake_case)]

mod commun;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIN: &str = "\n1 erreur(s), 0 avertissement(s)\n";
const RIEN: &str = "0 erreur(s), 0 avertissement(s)\n";

fn ecrire(racine: &Path, chemin: &str, texte: &str) {
    let f = racine.join(chemin);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, texte).unwrap();
}

/// Dossier neuf du test avec un fork (mini-fork et module `com.google.gwt.xml.XML`).
fn base(nom: &str) -> PathBuf {
    let racine = std::env::temp_dir().join(format!("modules-{nom}"));
    let _ = std::fs::remove_dir_all(&racine);
    let mini = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    commun::copier(&mini, &racine.join("fork"));
    ecrire(
        &racine,
        "fork/com/google/gwt/xml/XML.gwt.xml",
        "<module><source path=\"client\"/></module>",
    );
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    ecrire(
        &racine,
        "fork/com/google/gwt/xml/client/XmlParser.java",
        "package com.google.gwt.xml.client;\n\npublic class XmlParser {}\n",
    );
    racine
}

fn module(herite: &[&str], extra: &str) -> String {
    let inherits: String = herite
        .iter()
        .map(|h| format!("  <inherits name=\"{h}\"/>\n"))
        .collect();
    format!("<module>\n{inherits}{extra}</module>\n")
}

const ENTREE: &str =
    "  <source path=\"client\"/>\n  <entry-point class=\"com.acme.client.App\"/>\n";

fn lancer(racine: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(racine.join("fork"))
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

fn vue(racine: &Path, import: &str, type_simple: &str) {
    ecrire(
        racine,
        "projet/com/acme/client/Vue.java",
        &format!(
            "package com.acme.client;\n\nimport {import};\n\npublic class Vue {{\n    {type_simple} x;\n}}\n"
        ),
    );
}

#[test]
fn REQ020_AC1_AC2_type_du_fork_selon_les_modules_atteints() {
    let racine = base("fork");
    let xml = "com.google.gwt.xml.client.XmlParser";
    vue(&racine, xml, "XmlParser");
    let user = "com.google.gwt.user.User";
    let app = |herite: &[&str]| {
        ecrire(
            &racine,
            "projet/com/acme/App.gwt.xml",
            &module(herite, ENTREE),
        )
    };
    // XML non hérité : signalé.
    app(&[user]);
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        format!(
            "com/acme/client/Vue.java:3:8: erreur [type-non-client] type non client : {xml}{FIN}"
        )
    );
    assert_eq!(o.status.code(), Some(1));
    // Hérité directement.
    app(&[user, "com.google.gwt.xml.XML"]);
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
    // Hérité par un module du projet.
    app(&[user, "com.acme.Commun"]);
    ecrire(
        &racine,
        "projet/com/acme/Commun.gwt.xml",
        &module(&["com.google.gwt.xml.XML"], ""),
    );
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
}

#[test]
fn REQ020_AC3_type_de_bibliotheque_selon_les_modules_atteints() {
    let racine = base("lib");
    ecrire(
        &racine,
        "lib/com/lib/Lib.gwt.xml",
        "<module><source path=\"client\"/></module>",
    );
    ecrire(
        &racine,
        "lib/com/lib/client/Outil.java",
        "package com.lib.client;\n\npublic class Outil {}\n",
    );
    vue(&racine, "com.lib.client.Outil", "Outil");
    let lib = racine.join("lib");
    let args = ["--lib", lib.to_str().unwrap()];
    let user = "com.google.gwt.user.User";
    let app = |herite: &[&str]| {
        ecrire(
            &racine,
            "projet/com/acme/App.gwt.xml",
            &module(herite, ENTREE),
        )
    };
    app(&[user]);
    assert_eq!(
        texte(&lancer(&racine, &args)),
        format!(
            "com/acme/client/Vue.java:3:8: erreur [type-non-client] type non client : com.lib.client.Outil{FIN}"
        )
    );
    app(&[user, "com.lib.Lib"]);
    assert_eq!(texte(&lancer(&racine, &args)), RIEN);
    app(&[user, "com.acme.Commun"]);
    ecrire(
        &racine,
        "projet/com/acme/Commun.gwt.xml",
        &module(&["com.lib.Lib"], ""),
    );
    assert_eq!(texte(&lancer(&racine, &args)), RIEN);
}

#[test]
fn REQ020_AC4_module_du_projet_non_atteint() {
    let racine = base("admin");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(&["com.google.gwt.user.User"], ENTREE),
    );
    ecrire(
        &racine,
        "projet/com/acme/admin/Admin.gwt.xml",
        &module(
            &["com.google.gwt.user.User"],
            "  <source path=\"client\"/>\n",
        ),
    );
    ecrire(
        &racine,
        "projet/com/acme/admin/client/Panneau.java",
        "package com.acme.admin.client;\n\nimport java.lang.reflect.Method;\n\npublic class Panneau {}\n",
    );
    vue(&racine, "com.acme.admin.client.Panneau", "Panneau");
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        format!(
            "com/acme/client/Vue.java:3:8: erreur [type-non-client] type non client : com.acme.admin.client.Panneau{FIN}"
        )
    );
}

#[test]
fn REQ020_AC6_sans_module_d_entree_tout_compte_et_avertissement() {
    let racine = base("flat");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(
            &["com.google.gwt.user.User"],
            "  <source path=\"client\"/>\n",
        ),
    );
    ecrire(
        &racine,
        "projet/com/acme/client/Vue.java",
        "package com.acme.client;\n\nimport com.google.gwt.xml.client.XmlParser;\n\npublic class Vue {\n    String s;\n    XmlParser p;\n    Integer i;\n}\n",
    );
    let avert = ".:1:1: avertissement [aucun-module-entree] aucun module d'entrée : tous les modules comptent comme code client\n";
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        format!(
            "{avert}com/acme/client/Vue.java:8:5: erreur [type-indisponible] type indisponible côté client : Integer\n1 erreur(s), 1 avertissement(s)\n"
        )
    );
    assert_eq!(o.status.code(), Some(1));
    let json = texte(&lancer(&racine, &["--format", "json"]));
    assert!(json.contains("\"regle\":\"aucun-module-entree\""), "{json}");
    assert!(json.contains("\"fichier\":\".\""), "{json}");
    // Avec une liste de fichiers, l'avertissement n'est pas émis.
    let fichier = racine.join("projet/com/acme/client/Vue.java");
    let o = lancer(&racine, &[fichier.to_str().unwrap()]);
    assert!(!texte(&o).contains("aucun-module-entree"), "{}", texte(&o));
}

#[test]
fn REQ020_AC7_cycle_d_heritage_tolere() {
    let racine = base("cycle");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(&["com.google.gwt.user.User", "com.acme.A"], ENTREE),
    );
    ecrire(
        &racine,
        "projet/com/acme/A.gwt.xml",
        &module(&["com.acme.App"], "  <source path=\"partage\"/>\n"),
    );
    ecrire(
        &racine,
        "projet/com/acme/partage/Outil.java",
        "package com.acme.partage;\n\npublic class Outil {}\n",
    );
    vue(&racine, "com.acme.partage.Outil", "Outil");
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/A.gwt.xml:2:3: avertissement [heritage-cyclique] héritage cyclique : com.acme.A → com.acme.App → com.acme.A\ncom/acme/App.gwt.xml:3:3: avertissement [heritage-cyclique] héritage cyclique : com.acme.App → com.acme.A → com.acme.App\n0 erreur(s), 2 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn REQ020_AC5_option_module_remplace_les_modules_d_entree() {
    let racine = base("option");
    let xml = "com.google.gwt.xml.client.XmlParser";
    vue(&racine, xml, "XmlParser");
    // Aucun <entry-point> dans le module du projet.
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(
            &["com.google.gwt.user.User"],
            "  <source path=\"client\"/>\n",
        ),
    );
    let o = lancer(&racine, &["--module", "com.acme.App"]);
    assert_eq!(
        texte(&o),
        format!(
            "com/acme/client/Vue.java:3:8: erreur [type-non-client] type non client : {xml}{FIN}"
        )
    );
    assert_eq!(o.status.code(), Some(1));
    // Modules répétés : ceux du fork s'additionnent.
    let o = lancer(
        &racine,
        &[
            "--module",
            "com.acme.App",
            "--module",
            "com.google.gwt.xml.XML",
        ],
    );
    assert_eq!(texte(&o), RIEN);
    // Module introuvable.
    let o = lancer(&racine, &["--module", "com.acme.Absent"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(o.stderr).unwrap(),
        "erreur : module introuvable : com.acme.Absent\n"
    );
}

const AVERT_PARTAGE: &str =
    "com/acme/App.gwt.xml:4:3: avertissement [source-vide] chemin client vide : partage\n";

#[test]
fn REQ021_AC1_AC4_source_vide_avertissement_sans_changer_le_code_retour() {
    let racine = base("source-vide");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(&[], &format!("{ENTREE}  <source path=\"partage\"/>\n")),
    );
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    // Un fichier du mauvais paquet ne compte pas.
    ecrire(
        &racine,
        "projet/com/acme/autre/X.java",
        "package com.acme.autre;\n\npublic class X {}\n",
    );
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        format!("{AVERT_PARTAGE}0 erreur(s), 1 avertissement(s)\n")
    );
    assert_eq!(o.status.code(), Some(0));
    let json = texte(&lancer(&racine, &["--format", "json"]));
    assert!(json.contains("\"regle\":\"source-vide\""), "{json}");
    assert!(
        json.contains("\"fichier\":\"com/acme/App.gwt.xml\""),
        "{json}"
    );
    assert!(json.contains("chemin client vide : partage"), "{json}");
    assert_eq!(
        lancer(&racine, &["--format", "json"]).status.code(),
        Some(0)
    );
    // Un fichier du projet dans le chemin suffit, y compris un fichier non UTF-8.
    let p = racine.join("projet/com/acme/partage/Y.java");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, b"package com.acme.partage;\n// \xff\n").unwrap();
    assert!(!texte(&lancer(&racine, &[])).contains("source-vide"));
    // Avec un fichier donné, la règle n'est pas émise.
    std::fs::remove_file(&p).unwrap();
    let f = racine.join("projet/com/acme/client/App.java");
    assert!(!texte(&lancer(&racine, &[f.to_str().unwrap()])).contains("source-vide"));
    // Une erreur garde le code 1 avec l'avertissement.
    vue(&racine, "java.lang.Integer", "Integer");
    let o = lancer(&racine, &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(texte(&o).contains("[source-vide]"), "{}", texte(&o));
}

#[test]
fn REQ021_AC2_super_source_vide() {
    let racine = base("super-source-vide");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(&[], &format!("{ENTREE}  <super-source path=\"trad\"/>\n")),
    );
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/App.gwt.xml:4:3: avertissement [source-vide] chemin client vide : trad\n0 erreur(s), 1 avertissement(s)\n"
    );
    ecrire(
        &racine,
        "projet/com/acme/trad/java/lang/Foo.java",
        "package java.lang;\n\npublic class Foo {}\n",
    );
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
}

#[test]
fn REQ021_AC3_filtres_source_vide() {
    let racine = base("filtres-vide");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(
            &[],
            &format!(
                "{ENTREE}  <source path=\"partage\"><exclude name=\"**/Prive*.java\"/></source>\n"
            ),
        ),
    );
    ecrire(
        &racine,
        "projet/com/acme/client/App.java",
        "package com.acme.client;\n\npublic class App {}\n",
    );
    ecrire(
        &racine,
        "projet/com/acme/partage/Prive.java",
        "package com.acme.partage;\n\npublic class Prive {}\n",
    );
    assert_eq!(
        texte(&lancer(&racine, &[])),
        format!("{AVERT_PARTAGE}0 erreur(s), 1 avertissement(s)\n")
    );
    ecrire(
        &racine,
        "projet/com/acme/partage/Public.java",
        "package com.acme.partage;\n\npublic class Public {}\n",
    );
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
}

#[test]
fn REQ022_AC1_AC2_AC3_classe_d_entree_introuvable_ou_hors_chemin_client() {
    let racine = base("entry-point");
    let entree = |classe: &str| {
        format!("  <source path=\"client\"/>\n  <entry-point class=\"{classe}\"/>\n")
    };
    let classe = |paquet: &str, nom: &str| {
        ecrire(
            &racine,
            &format!("projet/{}/{nom}.java", paquet.replace('.', "/")),
            &format!(
                "package {paquet};\n\npublic class {nom} {{\n    public static class In {{}}\n}}\n"
            ),
        );
    };
    classe("com.acme.server", "App");
    let xml = |classe: &str, herite: &[&str]| {
        ecrire(
            &racine,
            "projet/com/acme/App.gwt.xml",
            &module(herite, &entree(classe)),
        );
    };
    // AC1 : classe absente du projet, position de l'élément.
    xml("com.acme.client.Absente", &[]);
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/App.gwt.xml:3:3: avertissement [entry-point-introuvable] classe d'entrée introuvable : com.acme.client.Absente\n0 erreur(s), 1 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(0));
    let json = texte(&lancer(&racine, &["--format", "json"]));
    assert!(
        json.contains("\"regle\":\"entry-point-introuvable\""),
        "{json}"
    );
    // Une classe du fork seulement est signalée introuvable.
    xml("java.lang.String", &[]);
    assert!(
        texte(&lancer(&racine, &[])).contains("classe d'entrée introuvable : java.lang.String")
    );
    // AC2 : classe du projet hors chemin client.
    xml("com.acme.server.App", &[]);
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/App.gwt.xml:3:3: avertissement [entry-point-introuvable] classe d'entrée hors chemin client : com.acme.server.App\n0 erreur(s), 1 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(0));
    // AC3 : sous le `client` implicite, sous un chemin du module, `$` d'une classe imbriquée.
    classe("com.acme.client", "App");
    ecrire(
        &racine,
        "projet/com/acme/App.gwt.xml",
        &module(&[], "  <entry-point class=\"com.acme.client.App\"/>\n"),
    );
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
    xml("com.acme.client.App", &[]);
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
    xml("com.acme.client.App$In", &[]);
    assert_eq!(texte(&lancer(&racine, &[])), RIEN);
    // AC3 : classe prise dans un module du projet hérité.
    ecrire(
        &racine,
        "projet/com/acme/Autre.gwt.xml",
        &module(&[], "  <source path=\"server\"/>\n"),
    );
    xml("com.acme.server.App", &["com.acme.Autre"]);
    let o = lancer(&racine, &[]);
    assert_eq!(texte(&o), RIEN);
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn REQ023_AC1_AC2_AC3_heritage_cyclique() {
    let racine = base("heritage");
    let xml = |nom: &str, herite: &[&str], entree: bool| {
        ecrire(
            &racine,
            &format!("projet/com/acme/{nom}.gwt.xml"),
            &module(herite, if entree { ENTREE } else { "" }),
        );
    };
    // AC1 : A et B s'héritent ; App hérite A sans être sur le cycle (AC3).
    xml("App", &["com.acme.A"], true);
    xml("A", &["com.acme.B"], false);
    xml("B", &["com.acme.A"], false);
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/A.gwt.xml:2:3: avertissement [heritage-cyclique] héritage cyclique : com.acme.A → com.acme.B → com.acme.A\ncom/acme/B.gwt.xml:2:3: avertissement [heritage-cyclique] héritage cyclique : com.acme.B → com.acme.A → com.acme.B\n0 erreur(s), 2 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(0));
    let json = texte(&lancer(&racine, &["--format", "json"]));
    assert!(json.contains("\"regle\":\"heritage-cyclique\""), "{json}");
    // AC2 : un module qui s'hérite lui-même.
    xml("A", &["com.acme.A"], false);
    xml("B", &[], false);
    let o = lancer(&racine, &[]);
    assert_eq!(
        texte(&o),
        "com/acme/A.gwt.xml:2:3: avertissement [heritage-cyclique] héritage cyclique : com.acme.A → com.acme.A\n0 erreur(s), 1 avertissement(s)\n"
    );
    assert_eq!(o.status.code(), Some(0));
}
