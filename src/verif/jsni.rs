//! Règles `jsni-type-introuvable`, `jsni-membre-absent`, `jsni-signature-invalide`, `jsni-arite`
//! et `type-non-client` sur les références `@type::membre(signature)(arguments)` du code JSNI.

use super::parcourir;
use crate::index::Recherche;
use crate::projet::ContexteFichier;
use crate::rapport::{Diagnostic, Regle};
use tree_sitter::Node;

/// Référence JSNI lue dans un bloc.
struct Reference<'t> {
    /// Octet du `@` dans le bloc.
    debut: usize,
    type_ecrit: &'t str,
    membre: &'t str,
    /// Texte entre les premières parenthèses (`*` compris).
    signature: Option<&'t str>,
    /// Nombre d'arguments de l'appel, s'il se lit sûrement.
    arguments: Option<usize>,
}

fn nom_valide(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Nombre d'arguments de l'appel qui s'ouvre à `texte[0]` (`(`) ; `None` si les parenthèses,
/// crochets et accolades ne s'équilibrent pas avant la fin du texte.
fn compter_arguments(texte: &str) -> Option<usize> {
    let (mut attendus, mut virgules, mut non_vide) = (Vec::new(), 0, false);
    let mut chars = texte.chars();
    while let Some(c) = chars.next() {
        match c {
            '(' => attendus.push(')'),
            '[' => attendus.push(']'),
            '{' => attendus.push('}'),
            ')' | ']' | '}' => {
                if attendus.pop()? != c {
                    return None;
                }
                if attendus.is_empty() {
                    return Some(if non_vide { virgules + 1 } else { 0 });
                }
            }
            '"' | '\'' => {
                loop {
                    match chars.next()? {
                        '\\' => {
                            chars.next();
                        }
                        f if f == c => break,
                        _ => {}
                    }
                }
                non_vide = true;
            }
            ',' if attendus.len() == 1 => virgules += 1,
            c if !c.is_whitespace() && !attendus.is_empty() => non_vide = true,
            _ => {}
        }
    }
    None
}

fn lire_reference(bloc: &str, debut: usize) -> Option<Reference<'_>> {
    let apres = &bloc[debut + 1..];
    let fin_type = apres.find(|c: char| !(nom_valide(c) || c == '.'))?;
    let (type_ecrit, reste) = apres.split_at(fin_type);
    let reste = reste.strip_prefix("::")?;
    let fin_membre = reste.find(|c: char| !nom_valide(c)).unwrap_or(reste.len());
    let (membre, mut reste) = reste.split_at(fin_membre);
    if type_ecrit.is_empty() || membre.is_empty() {
        return None;
    }
    let mut signature = None;
    let mut arguments = None;
    if let Some(interieur) = reste.strip_prefix('(') {
        let fermee = interieur.find(')')?;
        signature = Some(&interieur[..fermee]);
        reste = &interieur[fermee + 1..];
        if reste.starts_with('(') {
            arguments = compter_arguments(reste);
        }
    }
    Some(Reference {
        debut,
        type_ecrit,
        membre,
        signature,
        arguments,
    })
}

/// Types effacés (qualifiés, tableaux en `[]`) d'une signature JNI ; `None` si elle est mal formée.
fn lire_signature(signature: &str) -> Option<Vec<String>> {
    let mut types = Vec::new();
    let mut chars = signature.chars();
    while let Some(mut c) = chars.next() {
        let mut dimensions = 0;
        while c == '[' {
            dimensions += 1;
            c = chars.next()?;
        }
        let base = match c {
            'Z' => "boolean".to_string(),
            'B' => "byte".to_string(),
            'C' => "char".to_string(),
            'S' => "short".to_string(),
            'I' => "int".to_string(),
            'J' => "long".to_string(),
            'F' => "float".to_string(),
            'D' => "double".to_string(),
            'L' => {
                let mut nom = String::new();
                loop {
                    match chars.next()? {
                        ';' => break,
                        '/' | '$' => nom.push('.'),
                        c if nom_valide(c) => nom.push(c),
                        _ => return None,
                    }
                }
                if nom.is_empty() {
                    return None;
                }
                nom
            }
            _ => return None,
        };
        types.push(format!("{base}{}", "[]".repeat(dimensions)));
    }
    Some(types)
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

fn verifier_reference(ctx: &ContexteFichier, origine: usize, r: &Reference) -> Vec<Diagnostic> {
    let octet = origine + r.debut;
    let diag = |regle, message| vec![ctx.diagnostic(octet, regle, message)];
    let nom = r.type_ecrit.replace('$', ".");
    let Some(t) = ctx.index.chercher(&nom) else {
        return diag(
            Regle::JsniTypeIntrouvable,
            format!("type JSNI introuvable : {}", r.type_ecrit),
        );
    };
    if !t.client {
        return diag(Regle::TypeNonClient, format!("type non client : {}", t.nom));
    }
    let index = ctx.index;
    let ecrit = format!("{}::{}", r.type_ecrit, r.membre);
    let Some(signature) = r.signature else {
        return if index.chercher_champ(&t.nom, r.membre) == Recherche::Absent {
            diag(
                Regle::JsniMembreAbsent,
                format!("membre JSNI absent : {ecrit}"),
            )
        } else {
            Vec::new()
        };
    };
    let constructeur = r.membre == "new";
    if !constructeur && index.chercher_methode(&t.nom, r.membre, None) == Recherche::Absent {
        return diag(
            Regle::JsniMembreAbsent,
            format!("membre JSNI absent : {ecrit}"),
        );
    }
    if signature == "*" {
        return Vec::new();
    }
    let invalide = format!("signature JSNI invalide : {ecrit}({signature})");
    let Some(types) = lire_signature(signature) else {
        return diag(Regle::JsniSignatureInvalide, invalide);
    };
    let trouve = if constructeur {
        index.chercher_constructeur(&t.nom, &types)
    } else {
        index.chercher_signature(&t.nom, r.membre, &types)
    };
    if trouve == Recherche::Absent {
        return diag(Regle::JsniSignatureInvalide, invalide);
    }
    match r.arguments {
        Some(n) if n != types.len() => diag(
            Regle::JsniArite,
            format!(
                "arité JSNI incorrecte : {n} argument{} pour {} paramètre{}",
                pluriel(n),
                types.len(),
                pluriel(types.len())
            ),
        ),
        _ => Vec::new(),
    }
}

fn est_native(methode: Node) -> bool {
    methode
        .named_children(&mut methode.walk())
        .filter(|m| m.kind() == "modifiers")
        .any(|m| m.children(&mut m.walk()).any(|c| c.kind() == "native"))
}

pub fn verifier(ctx: &ContexteFichier) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    parcourir(ctx, &mut |n, _| {
        if n.kind() != "method_declaration" || !est_native(n) {
            return;
        }
        for bloc in n
            .named_children(&mut n.walk())
            .filter(|c| c.kind() == "block_comment")
        {
            let texte = bloc.utf8_text(ctx.texte.as_bytes()).unwrap_or("");
            if !(texte.starts_with("/*-{") && texte.ends_with("}-*/")) {
                continue;
            }
            for (i, _) in texte.match_indices('@') {
                if let Some(r) = lire_reference(texte, i) {
                    diagnostics.extend(verifier_reference(ctx, bloc.start_byte(), &r));
                }
            }
        }
    });
    diagnostics
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::verif::membres::tests::verifier_avec;

    const FOO: (&str, &str) = (
        "com/acme/client/Foo.java",
        "package com.acme.client;
public class Foo extends Base {
  public Foo(int a) {}
  public void bar(int a) {}
  public void deux(String s, int[] t, Foo.In u) {}
  public int champ;
  public static class In { public void m() {} }
}",
    );
    const BASE: (&str, &str) = (
        "com/acme/client/Base.java",
        "package com.acme.client;
public class Base { public void herite(long x) {} public int pere; }",
    );
    const HORS: (&str, &str) = (
        "com/acme/autre/Hors.java",
        "package com.acme.autre; public class Hors { public void m() {} }",
    );

    /// Vérifie un corps JSNI placé dans une méthode native de `A`.
    fn jsni(corps: &str) -> Vec<(usize, Regle, String)> {
        let texte = format!("class A {{\n  native void f() /*-{{\n{corps}\n  }}-*/;\n}}");
        let mut d = Vec::new();
        for (l, r, m) in verifier_avec(verifier, &texte, &[FOO, BASE, HORS]) {
            if matches!(
                r,
                Regle::JsniTypeIntrouvable
                    | Regle::JsniMembreAbsent
                    | Regle::JsniSignatureInvalide
                    | Regle::JsniArite
                    | Regle::TypeNonClient
            ) {
                d.push((l, r, m));
            }
        }
        d
    }

    #[test]
    fn REQ011_AC1_signature_invalide() {
        let d = jsni(
            "@com.acme.client.Foo::bar(Ljava/lang/String;)(x);\n@com.acme.client.Foo::bar(I)(1);",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].1, Regle::JsniSignatureInvalide);
        assert_eq!(
            d[0].2,
            "signature JSNI invalide : com.acme.client.Foo::bar(Ljava/lang/String;)"
        );
        assert_eq!(d[0].0, 4);
        let d = jsni("@com.acme.client.Foo::bar(Q)(x);");
        assert_eq!(d[0].1, Regle::JsniSignatureInvalide);
    }

    #[test]
    fn REQ011_AC2_etoile_verifie_l_existence_seulement() {
        let d = jsni("@com.acme.client.Foo::bar(*)(x, y);\n@com.acme.client.Foo::zut(*)(x);");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].2, "membre JSNI absent : com.acme.client.Foo::zut");
    }

    #[test]
    fn REQ011_AC3_champ_et_methode_absents() {
        let d = jsni(
            "@com.acme.client.Foo::champ;\n@com.acme.client.Foo::autre;\n@com.acme.client.Foo::nulle(I)(1);",
        );
        let msgs: Vec<_> = d.iter().map(|x| (x.0, x.1, x.2.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (
                    5,
                    Regle::JsniMembreAbsent,
                    "membre JSNI absent : com.acme.client.Foo::autre"
                ),
                (
                    6,
                    Regle::JsniMembreAbsent,
                    "membre JSNI absent : com.acme.client.Foo::nulle"
                ),
            ]
        );
    }

    #[test]
    fn REQ011_AC4_constructeur() {
        let d = jsni(
            "@com.acme.client.Foo::new(I)(1);\n@com.acme.client.Foo::new(J)(1);\n@com.acme.client.Foo::new(*)(1);",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].1, Regle::JsniSignatureInvalide);
        assert_eq!(
            d[0].2,
            "signature JSNI invalide : com.acme.client.Foo::new(J)"
        );
        // Constructeur par défaut d'une classe sans constructeur écrit.
        let d = jsni("@com.acme.client.Base::new()();\n@com.acme.client.Base::new(I)(1);");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].0, 5);
    }

    #[test]
    fn REQ011_AC5_arite() {
        let d = jsni(
            "@com.acme.client.Foo::bar(I)(1, 2);\n@com.acme.client.Foo::bar(I)(f(1, 2));\n@com.acme.client.Foo::bar(I)(\"a,b\");\n@com.acme.client.Foo::bar(I)();\n@com.acme.client.Foo::deux(Ljava/lang/String;[ILcom/acme/client/Foo$In;)(1);\n@com.acme.client.Foo::bar(I)(1, 2;",
        );
        let msgs: Vec<_> = d.iter().map(|x| (x.0, x.2.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (4, "arité JSNI incorrecte : 2 arguments pour 1 paramètre"),
                (7, "arité JSNI incorrecte : 0 argument pour 1 paramètre"),
                (8, "arité JSNI incorrecte : 1 argument pour 3 paramètres"),
            ]
        );
        assert!(d.iter().all(|x| x.1 == Regle::JsniArite));
    }

    #[test]
    fn REQ011_AC6_type_introuvable_ou_non_client() {
        let d = jsni(
            "@com.acme.Absente::m()();\n@com.acme.autre.Hors::m()();\n@com.google.gwt.dev.Compiler::x;",
        );
        let msgs: Vec<_> = d.iter().map(|x| (x.1, x.2.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (
                    Regle::JsniTypeIntrouvable,
                    "type JSNI introuvable : com.acme.Absente"
                ),
                (
                    Regle::TypeNonClient,
                    "type non client : com.acme.autre.Hors"
                ),
                (
                    Regle::TypeNonClient,
                    "type non client : com.google.gwt.dev.Compiler"
                ),
            ]
        );
    }

    #[test]
    fn REQ011_AC7_signatures_jni_en_entier() {
        assert!(lire_signature("Z B").is_none());
        assert_eq!(
            lire_signature("ZBCSIJFD[[ILjava/util/Map$Entry;[Lcom/acme/Foo;").unwrap(),
            [
                "boolean",
                "byte",
                "char",
                "short",
                "int",
                "long",
                "float",
                "double",
                "int[][]",
                "java.util.Map.Entry",
                "com.acme.Foo[]"
            ]
        );
        assert_eq!(lire_signature("").unwrap(), Vec::<String>::new());
        assert!(lire_signature("Ljava/lang/String").is_none());
        assert!(lire_signature("[").is_none());
        // Type imbriqué écrit avec `.` ou `$`, dans la référence et dans la signature.
        let d = jsni(
            "@com.acme.client.Foo.In::m()();\n@com.acme.client.Foo$In::m()();\n@com.acme.client.Foo::deux(Ljava/lang/String;[ILcom/acme/client/Foo$In;)(1,2,3);\n@com.acme.client.Foo::deux(Ljava/lang/String;[ILcom/acme/client/Foo;)(1,2,3);",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].0, 7);
        assert_eq!(d[0].1, Regle::JsniSignatureInvalide);
    }

    #[test]
    fn REQ011_AC8_parents_et_types_non_resolus() {
        let d = jsni(
            "@com.acme.client.Foo::herite(J)(1);\n@com.acme.client.Foo::pere;\n@com.acme.client.Foo::herite(I)(1);",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].0, 6);
        assert_eq!(d[0].1, Regle::JsniSignatureInvalide);
        // Parent inconnu : le membre n'est pas signalé comme absent ; paramètre non résolu : silence.
        let inconnu = (
            "com/acme/client/Fils.java",
            "package com.acme.client;
public class Fils extends Perdu { public void m(Mystere x, int y) {} }",
        );
        let texte = "class A {\n  native void f() /*-{\n@com.acme.client.Fils::m(Lcom/acme/Autre;I)(1,2);\n@com.acme.client.Fils::lointain;\n@com.acme.client.Fils::lointaine(I)(1);\n  }-*/;\n}";
        let d = verifier_avec(verifier, texte, &[inconnu]);
        let d: Vec<_> = d
            .iter()
            .filter(|x| x.1 != Regle::TypeIndisponible)
            .collect();
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn jsni_ignore_methodes_non_natives_et_blocs_ordinaires() {
        let d = verifier_avec(
            verifier,
            "class A {\n  void f() { /* @com.acme.Absente::m()() */ }\n  native void g() /* @com.acme.Absente::m()() */;\n}",
            &[],
        );
        assert!(d.is_empty(), "{d:?}");
    }
}
