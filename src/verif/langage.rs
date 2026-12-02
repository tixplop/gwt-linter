//! Règle `langage-non-supporte` : constructions du langage Java que le niveau accepté par le fork
//! ne permet pas.

use super::{parcourir, texte};
use crate::projet::ContexteFichier;
use crate::rapport::{Diagnostic, Regle};
use tree_sitter::Node;

fn a_enfant(n: Node, kind: &str) -> bool {
    n.children(&mut n.walk()).any(|c| c.kind() == kind)
}

fn est_champ(parent: Option<Node>, champ: &str, n: Node) -> bool {
    parent
        .and_then(|p| p.child_by_field_name(champ))
        .is_some_and(|c| c.id() == n.id())
}

/// Construction reconnue au nœud : (nom, niveau Java requis, octet de début).
fn construction(n: Node, ctx: &ContexteFichier) -> Option<(&'static str, u32, usize)> {
    let debut = n.start_byte();
    let parent = n.parent();
    let trouve = match n.kind() {
        "method_declaration"
            if parent.is_some_and(|p| p.kind() == "interface_body")
                && n.named_children(&mut n.walk())
                    .any(|m| m.kind() == "modifiers" && a_enfant(m, "private")) =>
        {
            ("méthode privée d'interface", 9)
        }
        "resource" if n.child_by_field_name("name").is_none() => ("variable existante dans try", 9),
        "object_creation_expression"
            if a_enfant(n, "class_body")
                && n.child_by_field_name("type")
                    .and_then(|t| {
                        t.named_children(&mut t.walk())
                            .find(|c| c.kind() == "type_arguments")
                    })
                    .is_some_and(|a| a.named_child_count() == 0) =>
        {
            ("diamant sur classe anonyme", 9)
        }
        "type_identifier" if texte(n, ctx.texte) == "var" => {
            let p = parent?;
            match p.kind() {
                "local_variable_declaration" | "enhanced_for_statement" | "resource"
                    if est_champ(parent, "type", n) =>
                {
                    ("var pour une variable locale", 10)
                }
                "formal_parameter"
                    if est_champ(parent, "type", n)
                        && p.parent()?
                            .parent()
                            .is_some_and(|l| l.kind() == "lambda_expression") =>
                {
                    ("var pour un paramètre de lambda", 11)
                }
                _ => return None,
            }
        }
        "switch_rule" => ("switch avec flèche", 14),
        "yield_statement" => ("yield", 14),
        "switch_label" => {
            let motif = n
                .named_children(&mut n.walk())
                .any(|c| matches!(c.kind(), "pattern" | "guard" | "null_literal"));
            if motif {
                ("motif dans un switch", 21)
            } else if n.named_child_count() > 1 {
                ("plusieurs valeurs dans un case", 14)
            } else {
                return None;
            }
        }
        "string_literal" if texte(n, ctx.texte).starts_with("\"\"\"") => ("bloc de texte", 15),
        "record_declaration" => ("record", 16),
        "instanceof_expression"
            if n.child_by_field_name("name").is_some()
                || n.child_by_field_name("pattern").is_some() =>
        {
            ("motif dans instanceof", 16)
        }
        "class_declaration" | "interface_declaration"
            if n.child_by_field_name("permits").is_some()
                || n.named_children(&mut n.walk()).any(|m| {
                    m.kind() == "modifiers" && (a_enfant(m, "sealed") || a_enfant(m, "non-sealed"))
                }) =>
        {
            ("classe scellée", 17)
        }
        "record_pattern" => ("motif de record", 21),
        "underscore_pattern" => ("variable anonyme _", 22),
        _ => return None,
    };
    Some((trouve.0, trouve.1, debut))
}

pub fn verifier(ctx: &ContexteFichier) -> Vec<Diagnostic> {
    let Some(accepte) = ctx.niveau_java else {
        return Vec::new();
    };
    let mut diagnostics = Vec::new();
    parcourir(ctx, &mut |n, _| {
        if let Some((nom, requis, octet)) = construction(n, ctx).filter(|c| c.1 > accepte) {
            diagnostics.push(ctx.diagnostic(
                octet,
                Regle::LangageNonSupporte,
                format!("{nom} : Java {requis} requis, le fork accepte Java {accepte}"),
            ));
        }
    });
    diagnostics
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::index::Index;
    use tree_sitter::Parser;

    fn verifier_niveau(niveau: Option<u32>, corps: &str) -> Vec<(usize, usize, String)> {
        let texte = format!("package com.acme.client;\n{corps}");
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_java::LANGUAGE.into())
            .unwrap();
        let arbre = parser.parse(&texte, None).unwrap();
        let index = Index::default();
        let ctx = ContexteFichier {
            chemin: "A.java",
            texte: &texte,
            arbre: &arbre,
            index: &index,
            niveau_java: niveau,
            dependances: None,
        };
        let mut sortie: Vec<_> = verifier(&ctx)
            .into_iter()
            .map(|d| {
                assert_eq!(d.regle, Regle::LangageNonSupporte);
                (d.ligne, d.colonne, d.message)
            })
            .collect();
        sortie.sort();
        sortie
    }

    /// Une construction : `corps` écrit sur la ligne 2 ; erreur à `colonne` au niveau `requis - 1`,
    /// rien au niveau `requis`.
    fn cas(requis: u32, nom: &str, corps: &str, colonne: usize) {
        let d = verifier_niveau(Some(requis - 1), corps);
        let attendu = format!(
            "{nom} : Java {requis} requis, le fork accepte Java {}",
            requis - 1
        );
        assert_eq!(d, [(2, colonne, attendu)], "{corps}");
        assert_eq!(verifier_niveau(Some(requis), corps), [], "{corps}");
    }

    #[test]
    fn REQ019_AC5_java_9() {
        cas(
            9,
            "méthode privée d'interface",
            "interface I { private void f() {} }",
            15,
        );
        cas(
            9,
            "variable existante dans try",
            "class A { void m(R r) { try (r) { } } }",
            30,
        );
        cas(
            9,
            "diamant sur classe anonyme",
            "class A { Object o = new B<>() { }; }",
            22,
        );
    }

    #[test]
    fn REQ019_AC5_java_10_et_11() {
        cas(
            10,
            "var pour une variable locale",
            "class A { void m() { var v = 1; } }",
            22,
        );
        cas(
            10,
            "var pour une variable locale",
            "class A { void m() { for (var i = 0;;) { } } }",
            27,
        );
        cas(
            10,
            "var pour une variable locale",
            "class A { void m(L l) { for (var s : l) { } } }",
            30,
        );
        cas(
            10,
            "var pour une variable locale",
            "class A { void m() { try (var r = x()) { } } }",
            27,
        );
        cas(
            11,
            "var pour un paramètre de lambda",
            "class A { Object f = (var x, int y) -> x; }",
            23,
        );
    }

    #[test]
    fn REQ019_AC5_java_14() {
        cas(
            14,
            "switch avec flèche",
            "class A { void m(int i) { switch (i) { case 1 -> f(); } } }",
            40,
        );
        cas(
            14,
            "yield",
            "class A { int m(int i) { return switch (i) { default: yield 1; }; } }",
            55,
        );
        cas(
            14,
            "plusieurs valeurs dans un case",
            "class A { void m(int i) { switch (i) { case 1, 2: break; } } }",
            40,
        );
    }

    #[test]
    fn REQ019_AC5_java_15_a_17() {
        cas(
            15,
            "bloc de texte",
            "class A { String s = \"\"\"\n  hi\"\"\"; }",
            22,
        );
        cas(16, "record", "record P(int x) { }", 1);
        cas(
            16,
            "motif dans instanceof",
            "class A { boolean b(Object o) { return o instanceof String s; } }",
            40,
        );
        cas(17, "classe scellée", "sealed interface S permits A { }", 1);
        cas(17, "classe scellée", "non-sealed class C { }", 1);
        cas(17, "classe scellée", "final class D permits E { }", 1);
    }

    #[test]
    fn REQ019_AC5_classe_scellee_une_seule_erreur() {
        let d = verifier_niveau(Some(11), "sealed class S permits A, B { }");
        assert_eq!(d.len(), 1, "{d:?}");
    }

    #[test]
    fn REQ019_AC5_java_21_et_22() {
        let sw =
            |c: &str| format!("class A {{ void m(Object o) {{ switch (o) {{ {c} -> f(); }} }} }}");
        cas(21, "motif dans un switch", &sw("case Integer i"), 43);
        cas(
            21,
            "motif dans un switch",
            &sw("case Integer i when i > 0"),
            43,
        );
        cas(21, "motif dans un switch", &sw("case null"), 43);
        cas(
            21,
            "motif de record",
            "class A { boolean b(Object o) { return o instanceof P(int x, int y); } }",
            53,
        );
        cas(
            22,
            "variable anonyme _",
            "class A { void m() { int _ = 1; } }",
            26,
        );
    }

    #[test]
    fn REQ019_AC6_niveau_accepte_ne_signale_pas() {
        let corps = "class A { void m(Object o) { var v = 1; switch (o) { case 1 -> f(); default -> g(); } String s = \"\"\"\n x\"\"\"; } }\nrecord P(int x) { }";
        let d = verifier_niveau(Some(11), corps);
        assert_eq!(d.len(), 4, "{d:?}");
        assert!(d.iter().all(|x| !x.2.starts_with("var ")), "{d:?}");
        assert!(d.iter().any(|x| x.2.starts_with("record ")), "{d:?}");
        assert_eq!(verifier_niveau(Some(17), corps), []);
        let d = verifier_niveau(
            Some(17),
            "class A { void m(Object o) { switch (o) { case Integer i -> f(); default -> g(); } } }",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].2.starts_with("motif dans un switch"), "{d:?}");
    }

    #[test]
    fn REQ019_AC4_niveau_inconnu_ne_signale_rien() {
        assert_eq!(
            verifier_niveau(None, "record P(int x) { }\nclass A { var v = 1; }"),
            []
        );
    }

    #[test]
    fn REQ019_AC7_rien_dans_incompatible_commentaire_chaine() {
        let d = verifier_niveau(
            Some(8),
            "// record P(int x) { }\n/* var v = 1; */\nclass A {\n  String s = \"record var yield\";\n  char c = 'x';\n  @GwtIncompatible void m() { var v = 1; }\n  @com.google.gwt.core.shared.GwtIncompatible record P(int x) { }\n}\n@GwtIncompatible class B { Object o = switch (1) { default -> 1; }; }",
        );
        assert_eq!(d, []);
    }

    #[test]
    fn REQ019_AC5_var_hors_declaration_non_signale() {
        let d = verifier_niveau(Some(8), "class A { void m() { int var = 1; var(); } }");
        assert_eq!(d, []);
    }
}
