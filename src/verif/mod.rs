//! Parcours commun de l'arbre d'un fichier client : saute commentaires, chaînes, annotations et
//! éléments `@GwtIncompatible`, et tient la pile des portées.

pub mod jsni;
pub mod langage;
pub mod membres;
pub mod portee;
pub mod receveurs;
pub mod types;

use crate::declarations::qualifier;
use crate::projet::ContexteFichier;
use portee::Portee;
use portee::Resolution;
use std::collections::HashSet;
use tree_sitter::Node;

/// Fin du parcours : la portée du fichier et les noms vus seulement dans les parties sautées.
pub struct Parcours<'a> {
    pub portee: Portee<'a>,
    pub ignores: HashSet<String>,
}

pub(super) fn texte<'t>(n: Node, src: &'t str) -> &'t str {
    n.utf8_text(src.as_bytes()).unwrap_or("")
}

pub(crate) fn est_type(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
    )
}

/// Corps d'un type déclaré (class, interface, enum, record, annotation).
pub(crate) fn corps_nomme(n: Node) -> bool {
    n.kind().ends_with("_body") && n.parent().is_some_and(|p| est_type(p.kind()))
}

/// Corps d'une classe anonyme (`new T() { … }`).
pub(crate) fn corps_anonyme(n: Node) -> bool {
    n.kind() == "class_body"
        && n.parent()
            .is_some_and(|p| p.kind() == "object_creation_expression")
}

pub(crate) fn a_gwt_incompatible(n: Node, src: &str) -> bool {
    if !(est_type(n.kind())
        || matches!(
            n.kind(),
            "method_declaration" | "constructor_declaration" | "field_declaration"
        ))
    {
        return false;
    }
    n.named_children(&mut n.walk())
        .filter(|m| m.kind() == "modifiers")
        .flat_map(|m| m.named_children(&mut m.walk()).collect::<Vec<_>>())
        .filter(|a| matches!(a.kind(), "annotation" | "marker_annotation"))
        .filter_map(|a| a.child_by_field_name("name"))
        .any(|nom| {
            let t = nom.utf8_text(src.as_bytes()).unwrap_or("");
            t.rsplit('.').next() == Some("GwtIncompatible")
        })
}

/// Noms (identifiants) présents dans une partie sautée.
fn collecter(n: Node, src: &str, ignores: &mut HashSet<String>) {
    if matches!(n.kind(), "identifier" | "type_identifier") {
        ignores.insert(n.utf8_text(src.as_bytes()).unwrap_or("").to_string());
    }
    for c in n.named_children(&mut n.walk()) {
        collecter(c, src, ignores);
    }
}

pub(crate) fn variables_de_type(n: Node, src: &str) -> Vec<String> {
    let Some(params) = n.child_by_field_name("type_parameters") else {
        return Vec::new();
    };
    params
        .named_children(&mut params.walk())
        .filter(|p| p.kind() == "type_parameter")
        .filter_map(|p| {
            p.named_children(&mut p.walk())
                .find(|c| c.kind() == "type_identifier")
        })
        .map(|c| c.utf8_text(src.as_bytes()).unwrap_or("").to_string())
        .collect()
}

/// Nom d'un type écrit sans espaces ni arguments de type (`List<String>` → `List`).
fn nom_sans_arguments(ecrit: &str) -> String {
    let sans_espaces: String = ecrit.split_whitespace().collect();
    sans_espaces.split('<').next().unwrap_or("").to_string()
}

type Visiteur<'v, 'a> = &'v mut dyn FnMut(Node<'a>, &Portee<'a>);

fn marcher<'a>(
    n: Node<'a>,
    ctx: &ContexteFichier<'a>,
    portee: &mut Portee<'a>,
    visiteur: Visiteur<'_, 'a>,
    ignores: &mut HashSet<String>,
) {
    if n.kind() == "string_literal" {
        // Contenu sauté, mais le visiteur voit le littéral (bloc de texte, REQ-019).
        visiteur(n, portee);
        return;
    }
    if matches!(
        n.kind(),
        "line_comment" | "block_comment" | "character_literal"
    ) {
        return;
    }
    if matches!(n.kind(), "annotation" | "marker_annotation") || a_gwt_incompatible(n, ctx.texte) {
        collecter(n, ctx.texte, ignores);
        return;
    }
    let nouvelles = variables_de_type(n, ctx.texte);
    let pousse = nouvelles.len();
    portee.variables_type.extend(nouvelles);
    // Le type englobant n'est en vigueur que dans son corps : ses parents s'y résolvent de dehors.
    let corps = corps_nomme(n);
    let anonyme = corps_anonyme(n);
    if corps || anonyme {
        let texte = |c: Node| c.utf8_text(ctx.texte.as_bytes()).unwrap_or("").to_string();
        let pere = portee
            .englobants
            .last()
            .map_or(portee.paquet.as_str(), String::as_str);
        let q = if corps {
            let nom = n.parent().and_then(|p| p.child_by_field_name("name"));
            qualifier(pere, &nom.map_or(String::new(), texte))
        } else {
            // Classe anonyme : son parent est le type créé, sinon inconnu (silence).
            let cree = n.parent().and_then(|p| p.child_by_field_name("type"));
            match cree.map(|c| portee.resoudre(&nom_sans_arguments(&texte(c)))) {
                Some(Resolution::Type(t)) => t.nom.clone(),
                _ => "?anonyme".to_string(),
            }
        };
        portee.englobants.push(q);
    }
    visiteur(n, portee);
    for c in n.named_children(&mut n.walk()) {
        marcher(c, ctx, portee, visiteur, ignores);
    }
    if corps || anonyme {
        portee.englobants.pop();
    }
    let reste = portee.variables_type.len() - pousse;
    portee.variables_type.truncate(reste);
}

/// Parcourt l'arbre en profondeur ; `visiteur` voit chaque nœud avec la portée en vigueur.
pub fn parcourir<'a>(ctx: &ContexteFichier<'a>, visiteur: Visiteur<'_, 'a>) -> Parcours<'a> {
    let mut portee = Portee::nouvelle(ctx);
    let mut ignores = HashSet::new();
    marcher(
        ctx.arbre.root_node(),
        ctx,
        &mut portee,
        visiteur,
        &mut ignores,
    );
    Parcours { portee, ignores }
}
