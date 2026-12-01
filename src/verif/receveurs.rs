//! Type sûr d'une expression receveur : variable locale, paramètre ou champ typés, `this`,
//! `super`, littéral de chaîne, maillon d'appel ou de champ au retour sûr. Tout le reste
//! (`var`, lambda sans type, paramètre de type, tableau, primitif, surcharges aux retours
//! différents) est incertain : `None`.

use super::portee::{Portee, Resolution};
use super::types::aplatir;
use super::{corps_anonyme, corps_nomme, nom_sans_arguments};
use crate::index::{Recherche, Type};
use tree_sitter::Node;

/// Type d'un receveur avec son écriture pour les messages.
pub(super) type Sur<'a> = (String, &'a Type);

/// Ce que désigne un nom simple à un endroit du fichier.
enum Nom<'a> {
    /// Ni variable, ni paramètre, ni champ visible.
    Aucun,
    /// Variable ou champ dont le type n'est pas sûr.
    Inconnu,
    Type(Sur<'a>),
}

/// Nombre d'arguments d'un appel, commentaires exclus.
pub(super) fn nb_arguments(args: Node) -> usize {
    args.named_children(&mut args.walk())
        .filter(|c| !c.is_extra())
        .count()
}

fn texte<'t>(n: Node, src: &'t str) -> &'t str {
    n.utf8_text(src.as_bytes()).unwrap_or("")
}

type Declaration<'t> = (Node<'t>, Option<Node<'t>>);

/// Noms déclarés par `c` avec leur type écrit (`None` : type non sûr).
fn declarations(c: Node) -> Vec<Declaration> {
    let ecrit = c.child_by_field_name("type");
    let sans_dimensions = |d: Node| {
        d.child_by_field_name("dimensions")
            .is_none()
            .then_some(ecrit)
            .flatten()
    };
    let declarateurs = |typee: bool| -> Vec<Declaration> {
        c.named_children(&mut c.walk())
            .filter(|d| d.kind() == "variable_declarator")
            .filter_map(|d| {
                Some((
                    d.child_by_field_name("name")?,
                    typee.then(|| sans_dimensions(d)).flatten(),
                ))
            })
            .collect()
    };
    match c.kind() {
        "local_variable_declaration" | "field_declaration" => declarateurs(true),
        "spread_parameter" => declarateurs(false),
        "formal_parameter" | "catch_formal_parameter" | "resource" | "enhanced_for_statement" => c
            .child_by_field_name("name")
            .map(|nom| (nom, sans_dimensions(c)))
            .into_iter()
            .collect(),
        "enum_constant" => c
            .child_by_field_name("name")
            .map(|nom| (nom, None))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// Noms que `a` met en portée pour `prev`, son enfant sur le chemin du nœud étudié.
fn declares_dans<'t>(a: Node<'t>, prev: Node<'t>) -> Vec<Declaration<'t>> {
    let mut v = declarations(a);
    if let Some(ps) = a
        .child_by_field_name("parameters")
        .filter(|_| a.kind() == "lambda_expression")
    {
        match ps.kind() {
            "identifier" => v.push((ps, None)),
            "inferred_parameters" => v.extend(ps.named_children(&mut ps.walk()).map(|i| (i, None))),
            _ => {}
        }
    }
    for c in a.named_children(&mut a.walk()) {
        match c.kind() {
            "local_variable_declaration" if c.end_byte() <= prev.start_byte() => {
                v.extend(declarations(c));
            }
            "field_declaration" | "enum_constant" | "catch_formal_parameter" => {
                v.extend(declarations(c));
            }
            "formal_parameters" | "enum_body_declarations" | "resource_specification" => {
                for d in c.named_children(&mut c.walk()) {
                    v.extend(declarations(d));
                }
            }
            _ => {}
        }
    }
    v
}

/// Type du type écrit `t` (nom, nom qualifié ou générique) ; `None` si ce n'est pas un type de
/// l'index (`var`, paramètre de type, tableau, primitif…).
fn type_ecrit<'a>(p: &Portee<'a>, src: &str, t: Node) -> Option<Sur<'a>> {
    let nom = match t.kind() {
        "type_identifier" | "scoped_type_identifier" => t,
        "generic_type" => t
            .named_children(&mut t.walk())
            .find(|c| matches!(c.kind(), "type_identifier" | "scoped_type_identifier"))?,
        _ => return None,
    };
    let ecrit = nom_sans_arguments(texte(nom, src));
    match p.resoudre(&ecrit) {
        Resolution::Type(t) => Some((ecrit, t)),
        _ => None,
    }
}

fn type_index<'a>(p: &Portee<'a>, nom: Option<String>) -> Option<Sur<'a>> {
    let t = p.index.chercher(&nom?)?;
    Some((t.nom.clone(), t))
}

/// Ce que désigne `nom` écrit en `n` : variable, paramètre ou champ le plus proche (portée Java).
fn chercher_nom<'a>(p: &Portee<'a>, src: &str, n: Node, nom: &str) -> Nom<'a> {
    let mut prev = n;
    let mut niveau = 0;
    while let Some(a) = prev.parent() {
        let trouve = declares_dans(a, prev)
            .into_iter()
            .find(|(d, _)| texte(*d, src) == nom);
        if let Some((_, t)) = trouve {
            return t
                .and_then(|t| type_ecrit(p, src, t))
                .map_or(Nom::Inconnu, Nom::Type);
        }
        if corps_nomme(a) || corps_anonyme(a) {
            let q = p.englobants.len().checked_sub(niveau + 1);
            if let Some(q) = q.map(|i| p.englobants[i].as_str())
                && p.index.chercher_champ(q, nom) == Recherche::Trouve
            {
                return type_index(p, p.index.type_du_champ(q, nom))
                    .map_or(Nom::Inconnu, Nom::Type);
            }
            niveau += 1;
        }
        prev = a;
    }
    Nom::Aucun
}

/// Type client désigné par un qualificatif `A`, `a.b.C` ou `C.Imbrique`, avec son écriture.
fn type_nomme<'a>(p: &Portee<'a>, src: &str, objet: Node) -> Option<Sur<'a>> {
    let segments = aplatir(objet, src)?;
    let mut tete = objet;
    while tete.kind() == "field_access" {
        tete = tete.child_by_field_name("object")?;
    }
    if !matches!(chercher_nom(p, src, tete, segments[0]), Nom::Aucun) {
        return None;
    }
    let ecrit = segments.join(".");
    match p.resoudre(&ecrit) {
        Resolution::Type(t) if t.client => Some((ecrit, t)),
        _ => None,
    }
}

/// Classe qui contient `n`, sauf classe anonyme ou corps de constante d'enum (inconnus de l'index).
fn classe_courante<'a>(p: &Portee<'a>, n: Node) -> Option<&'a Type> {
    let mut c = n.parent();
    while let Some(a) = c {
        if corps_nomme(a) {
            return p.index.chercher(p.englobants.last()?);
        }
        if a.kind() == "class_body" {
            return None;
        }
        c = a.parent();
    }
    None
}

fn type_sur<'a>(p: &Portee<'a>, src: &str, n: Node) -> Option<Sur<'a>> {
    match n.kind() {
        "parenthesized_expression" => type_sur(p, src, n.named_child(0)?),
        "identifier" => match chercher_nom(p, src, n, texte(n, src)) {
            Nom::Type(s) => Some(s),
            _ => None,
        },
        "this" => classe_courante(p, n).map(|t| (t.nom.clone(), t)),
        "super" => {
            let parent = classe_courante(p, n)?.parent.clone();
            type_index(p, parent)
        }
        "string_literal" => type_index(p, Some("java.lang.String".into())),
        "field_access" => {
            let (_, t) = lire(p, src, n.child_by_field_name("object")?)?;
            let champ = texte(n.child_by_field_name("field")?, src);
            type_index(p, p.index.type_du_champ(&t.nom, champ))
        }
        "method_invocation" => {
            let (_, t) = lire(p, src, n.child_by_field_name("object")?)?;
            let nom = texte(n.child_by_field_name("name")?, src);
            let nb = nb_arguments(n.child_by_field_name("arguments")?);
            type_index(p, p.index.retour_methode(&t.nom, nom, nb))
        }
        _ => None,
    }
}

fn lire<'a>(p: &Portee<'a>, src: &str, n: Node) -> Option<Sur<'a>> {
    type_nomme(p, src, n).or_else(|| type_sur(p, src, n))
}

/// Type client sûr du receveur `n`, avec son écriture.
pub(super) fn receveur<'a>(p: &Portee<'a>, src: &str, n: Node) -> Option<Sur<'a>> {
    lire(p, src, n).filter(|(_, t)| t.client)
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use crate::rapport::Regle;
    use crate::verif::membres::tests::verifier_texte;

    const BOITE: (&str, &str) = (
        "com/acme/client/Boite.java",
        "package com.acme.client;
public class Boite<E extends Comparable<E>> {
    public E get(int i) { return null; }
    public E[] tab() { return null; }
    public int n() { return 0; }
    public Boite<E> suivante() { return null; }
    public Chaine nom() { return null; }
    public Chaine nom(int a) { return null; }
    public Nombre nom(String a) { return null; }
    public void each(Object f) {}
    public Boite autre;
    public E valeur;
}
class Chaine {}
class Nombre {}",
    );

    const PERSONNE: (&str, &str) = (
        "com/acme/client/Personne.java",
        "package com.acme.client;
public class Personne { public String nom; public String getNom() { return nom; } }",
    );

    const REPEAT: (&str, &str) = (
        "com/acme/client/Outils.java",
        "package com.acme.client; public class Outils { public String repeat(int n) { return null; } }",
    );

    fn messages(d: &[(usize, Regle, String)]) -> Vec<&str> {
        d.iter().map(|x| x.2.as_str()).collect()
    }

    #[test]
    fn REQ008_AC1_variable_parametre_et_champ_types() {
        let d = verifier_texte(
            "import java.util.List;
class A { String champ; List<String> liste;
void m(String p) { String s = \"\"; s.repeat(3); p.repeat(3); champ.repeat(3); liste.zut(); s.length(); }
void n() { for (String e : new String[0]) { e.repeat(2); } }
}",
            &[],
        );
        let repeat = "méthode absente du fork : String.repeat";
        assert_eq!(
            messages(&d),
            [
                repeat,
                repeat,
                repeat,
                "méthode absente du fork : List.zut",
                repeat
            ],
            "{d:?}"
        );
    }

    #[test]
    fn REQ008_AC2_litteral_this_et_super() {
        let d = verifier_texte(
            "class Base { void rep() {} }
class A extends Base { void m() { \"abc\".repeat(3); this.zut(); super.rep2(); this.rep(); super.rep(); }
void k() { new Object() { void q() { this.inconnu(); } }; } }",
            &[],
        );
        assert_eq!(
            messages(&d),
            [
                "méthode absente du fork : java.lang.String.repeat",
                "méthode absente : com.acme.client.A.zut",
                "méthode absente : com.acme.client.Base.rep2",
            ],
            "{d:?}"
        );
    }

    #[test]
    fn REQ008_AC3_chaine_de_maillons_surs() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class A { String nom; void m(Widget w, Boite<String> b, Personne p) {
Widget.formater(\"a\").repeat(3); w.nom.repeat(2); this.nom.repeat(4); p.nom.repeat(5); p.getNom().repeat(6); b.suivante().suivante().zut(); b.autre.autre.zut();
} }",
            &[BOITE, PERSONNE],
        );
        let repeat = "méthode absente du fork : java.lang.String.repeat";
        let zut = "méthode absente : com.acme.client.Boite.zut";
        assert_eq!(
            messages(&d),
            [repeat, repeat, repeat, repeat, repeat, zut, zut],
            "{d:?}"
        );
    }

    #[test]
    fn REQ008_AC4_champ_absent_sur_receveur_sur() {
        let d = verifier_texte(
            "class A { void m(Boite<String> p) { int a = p.inconnu; Object o = p.autre; Object v = p.suivante().zut; } }",
            &[BOITE],
        );
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d.iter().all(|x| x.1 == Regle::ChampAbsent));
        assert_eq!(d[0].2, "champ absent : Boite.inconnu");
        assert_eq!(d[1].2, "champ absent : com.acme.client.Boite.zut");
    }

    #[test]
    fn REQ008_AC5_receveurs_incertains_silencieux() {
        let d = verifier_texte(
            "class A<T> { T t; String[] tab; void m(Boite<String> b, T gen, String[] arr, int prim) {
var x = \"\"; x.repeat(3);
b.each(l -> l.repeat(3)); b.each((l, k) -> l.repeat(3));
b.get(0).foo(); b.tab().foo(); b.n().foo(); b.valeur.foo(); b.tab()[0].foo(); b.nom(1).foo(); b.nom(\"a\").foo();
gen.foo(); t.foo(); arr.foo(); tab.foo(); prim.foo(); b.nom().x();
} }",
            &[BOITE],
        );
        // Seule la surcharge d'arité 0 a un retour unique : `b.nom(1)` et `b.nom(\"a\")` se taisent.
        assert_eq!(
            messages(&d),
            ["méthode absente : com.acme.client.Chaine.x"],
            "{d:?}"
        );
    }

    #[test]
    fn REQ008_AC6_portee_java() {
        let d = verifier_texte(
            "class A { String s;
void a(Outils s) { s.repeat(3); }
void b() { s.repeat(3); }
void c() { { Outils s = null; s.repeat(1); } s.repeat(2); }
void d(Outils String) { String.repeat(3); }
void e() { String.format(\"x\"); Outils String = null; String.repeat(1); }
void f() { Runnable r = () -> { Outils s = null; s.repeat(1); }; }
}",
            &[REPEAT],
        );
        let lignes: Vec<usize> = d.iter().map(|x| x.0).collect();
        assert_eq!(lignes, [4, 5, 7], "{d:?}");
        assert_eq!(d[0].2, "méthode absente du fork : String.repeat");
        assert_eq!(d[2].2, "méthode absente du fork : String.format");
    }
}
