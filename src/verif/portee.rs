//! Résolution d'un nom de type écrit dans un fichier client.

use super::texte;
use super::{ContexteFichier, est_type};
use crate::declarations::{lire_import, qualifier};
use crate::index::{Index, Type};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// Résultat d'une résolution : seul `Absent` ou un type hors client produit une erreur.
#[derive(Debug, Clone, Copy)]
pub enum Resolution<'a> {
    /// Type de l'index (client ou non).
    Type(&'a Type),
    /// Nom valide qui n'est pas dans l'index (paramètre de type, classe locale, import statique).
    Libre,
    /// Un import `*` ou un parent inconnu peut l'expliquer.
    Incertain,
    Absent,
}

/// Ce qui est visible à un endroit d'un fichier.
pub struct Portee<'a> {
    pub index: &'a Index,
    pub paquet: String,
    /// Imports simples : nom simple → nom qualifié.
    pub imports: HashMap<String, String>,
    /// Imports simples dans l'ordre du fichier : (octet du nom, nom qualifié).
    pub imports_simples: Vec<(usize, String)>,
    jokers: Vec<String>,
    statiques: HashSet<String>,
    joker_statique: bool,
    /// Noms simples des types déclarés dans le fichier (y compris locaux ou anonymes).
    types_locaux: HashSet<String>,
    /// Noms de variables, paramètres, champs et constantes d'énumération du fichier.
    pub variables: HashSet<String>,
    /// Types englobants (noms qualifiés), le plus externe d'abord.
    pub(super) englobants: Vec<String>,
    pub(super) variables_type: Vec<String>,
}

fn nom_importe(n: Node) -> Option<Node> {
    n.named_children(&mut n.walk())
        .find(|c| matches!(c.kind(), "identifier" | "scoped_identifier"))
}

impl<'a> Portee<'a> {
    pub fn nouvelle(ctx: &ContexteFichier<'a>) -> Portee<'a> {
        let mut p = Portee {
            index: ctx.index,
            paquet: String::new(),
            imports: HashMap::new(),
            imports_simples: Vec::new(),
            jokers: Vec::new(),
            statiques: HashSet::new(),
            joker_statique: false,
            types_locaux: HashSet::new(),
            variables: HashSet::new(),
            englobants: Vec::new(),
            variables_type: Vec::new(),
        };
        let racine = ctx.arbre.root_node();
        for n in racine.named_children(&mut racine.walk()) {
            match n.kind() {
                "package_declaration" => {
                    p.paquet = nom_importe(n).map_or(String::new(), |c| texte(c, ctx.texte).into());
                }
                "import_declaration" => p.importer(n, ctx.texte),
                _ => {}
            }
        }
        p.collecter_noms(racine, ctx.texte);
        p
    }

    fn importer(&mut self, n: Node, src: &str) {
        let Some(i) = lire_import(n, src.as_bytes()) else {
            return;
        };
        match (i.statique, i.joker) {
            (true, true) => self.joker_statique = true,
            (true, false) => {
                self.statiques
                    .insert(i.nom.rsplit('.').next().unwrap_or("").to_string());
            }
            (false, true) => self.jokers.push(i.nom),
            (false, false) => {
                if let Some((_, simple)) = i.nom.rsplit_once('.') {
                    self.imports.insert(simple.to_string(), i.nom.clone());
                    self.imports_simples.push((i.debut, i.nom));
                }
            }
        }
    }

    fn collecter_noms(&mut self, racine: Node, src: &str) {
        let (types, variables) = noms_declares(racine, src);
        self.types_locaux.extend(types);
        self.variables.extend(variables);
    }

    /// Nom du type imbriqué `nom` dans `q`, ses parents et ses interfaces ; le booléen dit si un
    /// ancêtre est inconnu (il pourrait alors porter ce nom).
    fn membre(&self, q: &str, nom: &str) -> (Option<String>, bool) {
        let mut vus = HashSet::new();
        let mut a_voir = vec![q.to_string()];
        let mut inconnu = false;
        while let Some(c) = a_voir.pop() {
            if !vus.insert(c.clone()) {
                continue;
            }
            let fils = format!("{c}.{nom}");
            if self.index.chercher(&fils).is_some() {
                return (Some(fils), false);
            }
            match self.index.chercher(&c) {
                Some(t) => a_voir.extend(
                    t.parent
                        .iter()
                        .chain(&t.interfaces)
                        .filter(|p| p.as_str() != "java.lang.Object")
                        .cloned(),
                ),
                None => inconnu |= c != "java.lang.Object",
            }
        }
        (None, inconnu)
    }

    /// Un type englobant ou l'un de ses ancêtres est inconnu de l'index.
    pub fn ancetres_incertains(&self) -> bool {
        self.englobants.iter().any(|q| self.membre(q, "").1)
    }

    /// `nom` est un champ d'un type englobant ou d'un de ses ancêtres connus.
    pub fn champ_herite(&self, nom: &str) -> bool {
        let mut vus = HashSet::new();
        let mut a_voir: Vec<String> = self.englobants.clone();
        while let Some(c) = a_voir.pop() {
            if let (true, Some(t)) = (vus.insert(c.clone()), self.index.chercher(&c)) {
                if t.champs.iter().any(|f| f.nom == nom) {
                    return true;
                }
                a_voir.extend(t.parent.iter().chain(&t.interfaces).cloned());
            }
        }
        false
    }

    /// Nom pleinement qualifié (éventuellement terminé par des types imbriqués).
    pub fn qualifie(&self, segments: &[&str]) -> Resolution<'a> {
        for k in (1..=segments.len()).rev() {
            let prefixe = segments[..k].join(".");
            if self.index.chercher(&prefixe).is_some() {
                return self.imbriques(prefixe, &segments[k..]);
            }
        }
        Resolution::Absent
    }

    fn imbriques(&self, base: String, suite: &[&str]) -> Resolution<'a> {
        let mut courant = base;
        for s in suite {
            match self.membre(&courant, s) {
                (Some(q), _) => courant = q,
                (None, true) => return Resolution::Incertain,
                (None, false) => return Resolution::Absent,
            }
        }
        self.index
            .chercher(&courant)
            .map_or(Resolution::Absent, Resolution::Type)
    }

    /// Résout un nom de type tel qu'écrit (simple ou séparé par des points).
    pub fn resoudre(&self, nom: &str) -> Resolution<'a> {
        let segments: Vec<&str> = nom.split('.').collect();
        let tete = segments[0];
        if tete.chars().next().is_some_and(char::is_lowercase) && segments.len() > 1 {
            return self.qualifie(&segments);
        }
        match self.simple(tete) {
            Resolution::Type(t) => self.imbriques(t.nom.clone(), &segments[1..]),
            Resolution::Absent if segments.len() > 1 => self.qualifie(&segments),
            r => r,
        }
    }

    fn simple(&self, nom: &str) -> Resolution<'a> {
        if self.variables_type.iter().any(|v| v == nom) || nom == "var" {
            return Resolution::Libre;
        }
        let mut inconnu = false;
        for q in self.englobants.iter().rev() {
            if q.rsplit('.').next() == Some(nom) {
                return self
                    .index
                    .chercher(q)
                    .map_or(Resolution::Libre, Resolution::Type);
            }
            match self.membre(q, nom) {
                (Some(f), _) => return self.imbriques(f, &[]),
                (None, i) => inconnu |= i,
            }
        }
        if let Some(q) = self.imports.get(nom) {
            return self.qualifie(&q.split('.').collect::<Vec<_>>());
        }
        if self.statiques.contains(nom) {
            return Resolution::Libre;
        }
        let local = qualifier(&self.paquet, nom);
        if let Some(t) = self.index.chercher(&local) {
            return Resolution::Type(t);
        }
        let candidats: Vec<&Type> = self
            .jokers
            .iter()
            .map(String::as_str)
            .chain(["java.lang"])
            .filter_map(|p| self.index.chercher(&format!("{p}.{nom}")))
            .collect();
        if let Some(t) = candidats.iter().find(|t| t.client).or(candidats.first()) {
            return Resolution::Type(t);
        }
        if self.types_locaux.contains(nom) {
            return Resolution::Libre;
        }
        if inconnu || !self.jokers.is_empty() || self.joker_statique {
            return Resolution::Incertain;
        }
        Resolution::Absent
    }
}

/// Noms des types déclarés et des variables, paramètres et champs déclarés dans l'arbre `racine`.
pub(crate) fn noms_declares(racine: Node, src: &str) -> (Vec<String>, HashSet<String>) {
    let mut types = Vec::new();
    let mut variables = HashSet::new();
    let mut pile = vec![racine];
    while let Some(n) = pile.pop() {
        let nom = n
            .child_by_field_name("name")
            .map(|c| texte(c, src).to_string());
        match n.kind() {
            k if est_type(k) => types.extend(nom),
            "variable_declarator"
            | "formal_parameter"
            | "catch_formal_parameter"
            | "resource"
            | "enum_constant"
            | "enhanced_for_statement" => {
                variables.extend(nom);
            }
            "lambda_expression" => {
                if let Some(ps) = n.child_by_field_name("parameters") {
                    if ps.kind() == "identifier" {
                        variables.insert(texte(ps, src).to_string());
                    }
                    if ps.kind() == "inferred_parameters" {
                        for i in ps.named_children(&mut ps.walk()) {
                            variables.insert(texte(i, src).to_string());
                        }
                    }
                }
            }
            _ => {}
        }
        pile.extend(n.named_children(&mut n.walk()));
    }
    (types, variables)
}
