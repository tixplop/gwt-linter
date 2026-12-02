//! Extraction tree-sitter des déclarations d'un fichier Java.

use crate::index::{Champ, Genre, INCONNU, Methode, Origine, Type};
use crate::verif::portee::noms_declares;
use crate::verif::{a_gwt_incompatible, est_type, variables_de_type};
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::{Node, Parser};

const OBJET: &str = "java.lang.Object";

/// Déclarations d'un fichier : paquet (vide si absent) et types, imbriqués compris.
#[derive(Debug, Default)]
pub struct Declarations {
    pub paquet: String,
    pub types: Vec<Type>,
}

/// Extrait les déclarations de `texte`. `existe` dit si un nom qualifié est un type connu de la
/// même source : sans lui, un nom simple qui n'est ni importé ni déclaré dans le fichier reste inconnu.
pub fn extraire(texte: &str, origine: Origine, existe: &dyn Fn(&str) -> bool) -> Declarations {
    extraire_selon(texte, origine, existe, true)
}

/// Comme `extraire`, sans les références : pour la première passe, qui ne sert qu'aux noms.
pub fn extraire_noms(texte: &str, origine: Origine) -> Declarations {
    extraire_selon(texte, origine, &|_| false, false)
}

fn extraire_selon(
    texte: &str,
    origine: Origine,
    existe: &dyn Fn(&str) -> bool,
    avec_references: bool,
) -> Declarations {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .expect("grammaire Java");
    let Some(arbre) = parser.parse(texte, None) else {
        return Declarations::default();
    };
    let racine = arbre.root_node();
    let mut ctx = Contexte {
        src: texte.as_bytes(),
        origine,
        paquet: String::new(),
        imports: HashMap::new(),
        jokers: Vec::new(),
        declares: HashSet::new(),
        existe,
        types: Vec::new(),
        locaux: HashSet::new(),
        variables: HashSet::new(),
    };
    let mut cursor = racine.walk();
    for n in racine.named_children(&mut cursor) {
        match n.kind() {
            "package_declaration" => {
                ctx.paquet = n
                    .named_children(&mut n.walk())
                    .find(|c| matches!(c.kind(), "identifier" | "scoped_identifier"))
                    .map(|c| ctx.texte(c).to_string())
                    .unwrap_or_default();
            }
            "import_declaration" => ctx.importer(n),
            _ => {}
        }
    }
    let pere = ctx.paquet.clone();
    for n in racine.named_children(&mut cursor) {
        ctx.noms_declares(n, &pere);
    }
    for n in racine.named_children(&mut cursor) {
        ctx.declarer(n, &[], &HashMap::new());
    }
    if !avec_references {
        return Declarations {
            paquet: ctx.paquet,
            types: ctx.types,
        };
    }
    ctx.classes_locales(racine);
    ctx.variables = noms_declares(racine, texte).1;
    let mut references = BTreeSet::new();
    ctx.references(racine, &mut Vec::new(), &mut Vec::new(), &mut references);
    for t in &mut ctx.types {
        t.references = references.iter().cloned().collect();
    }
    Declarations {
        paquet: ctx.paquet,
        types: ctx.types,
    }
}

/// Nom qualifié d'un membre `nom` de `pere` (paquet ou type) ; `pere` vide : `nom` seul.
pub fn qualifier(pere: &str, nom: &str) -> String {
    if pere.is_empty() {
        nom.to_string()
    } else {
        format!("{pere}.{nom}")
    }
}

/// Un `import` lu : nom (sans `*`), statique ou non, avec `*` ou non, et position du nom.
pub struct ImportLu {
    pub nom: String,
    pub statique: bool,
    pub joker: bool,
    pub debut: usize,
}

pub fn lire_import(n: Node, src: &[u8]) -> Option<ImportLu> {
    let nom = n
        .named_children(&mut n.walk())
        .find(|c| matches!(c.kind(), "identifier" | "scoped_identifier"))?;
    Some(ImportLu {
        nom: nom.utf8_text(src).unwrap_or("").to_string(),
        statique: n.children(&mut n.walk()).any(|c| c.kind() == "static"),
        joker: n
            .named_children(&mut n.walk())
            .any(|c| c.kind() == "asterisk"),
        debut: nom.start_byte(),
    })
}

fn genre(kind: &str) -> Option<Genre> {
    Some(match kind {
        "class_declaration" => Genre::Classe,
        "interface_declaration" => Genre::Interface,
        "enum_declaration" => Genre::Enum,
        "annotation_type_declaration" => Genre::Annotation,
        _ => return None,
    })
}

struct Contexte<'a> {
    src: &'a [u8],
    origine: Origine,
    paquet: String,
    /// Imports simples : nom simple → nom qualifié.
    imports: HashMap<String, String>,
    /// Paquets importés avec `*`.
    jokers: Vec<String>,
    /// Noms qualifiés des types déclarés dans le fichier.
    declares: HashSet<String>,
    existe: &'a dyn Fn(&str) -> bool,
    types: Vec<Type>,
    /// Noms des classes locales du fichier (masquent les types du même nom).
    locaux: HashSet<String>,
    /// Noms de variables, paramètres et champs du fichier (masquent un qualificatif).
    variables: HashSet<String>,
}

impl Contexte<'_> {
    fn texte(&self, n: Node) -> &str {
        n.utf8_text(self.src).unwrap_or("")
    }

    fn texte_src(&self) -> &str {
        std::str::from_utf8(self.src).unwrap_or("")
    }

    fn nom_de(&self, n: Node) -> String {
        n.child_by_field_name("name")
            .map(|c| self.texte(c).to_string())
            .unwrap_or_default()
    }

    fn importer(&mut self, n: Node) {
        let Some(i) = lire_import(n, self.src) else {
            return;
        };
        match (i.statique, i.joker) {
            (true, _) => {}
            (false, true) => self.jokers.push(i.nom),
            (false, false) => {
                if let Some((_, simple)) = i.nom.rsplit_once('.') {
                    self.imports.insert(simple.to_string(), i.nom);
                }
            }
        }
    }

    fn noms_declares(&mut self, n: Node, pere: &str) {
        if genre(n.kind()).is_none() {
            return;
        }
        let q = qualifier(pere, &self.nom_de(n));
        self.declares.insert(q.clone());
        if let Some(corps) = n.child_by_field_name("body") {
            for m in membres(corps) {
                self.noms_declares(m, &q);
            }
        }
    }

    /// Résout un nom de type ; `portee` : types englobants (le plus externe d'abord).
    fn resoudre(&self, nom: &str, portee: &[String], tvars: &HashMap<String, String>) -> String {
        self.resoudre_selon(nom, portee, tvars, false)
    }

    /// Comme `resoudre`, mais `certain` refuse les imports `*` et `java.lang` (REQ-025).
    fn resoudre_selon(
        &self,
        nom: &str,
        portee: &[String],
        tvars: &HashMap<String, String>,
        certain: bool,
    ) -> String {
        if let Some(e) = tvars.get(nom) {
            return e.clone();
        }
        if let Some((tete, reste)) = nom.split_once('.') {
            let t = self.resoudre_selon(tete, portee, tvars, certain);
            if t != INCONNU {
                return format!("{t}.{reste}");
            }
            let minuscule = tete.chars().next().is_some_and(char::is_lowercase);
            return if minuscule {
                nom.to_string()
            } else {
                INCONNU.to_string()
            };
        }
        for q in portee.iter().rev() {
            if q.rsplit('.').next() == Some(nom) {
                return q.clone();
            }
            let fils = format!("{q}.{nom}");
            if self.declares.contains(&fils) {
                return fils;
            }
        }
        if let Some(q) = self.imports.get(nom) {
            return q.clone();
        }
        let local = qualifier(&self.paquet, nom);
        if self.declares.contains(&local) || (self.existe)(&local) {
            return local;
        }
        if certain {
            return INCONNU.to_string();
        }
        let candidats: Vec<String> = self
            .jokers
            .iter()
            .map(String::as_str)
            .chain(["java.lang"])
            .map(|p| format!("{p}.{nom}"))
            .filter(|c| (self.existe)(c))
            .collect();
        match candidats.as_slice() {
            [un] => un.clone(),
            _ => INCONNU.to_string(),
        }
    }

    /// Collecte les classes locales (types déclarés ailleurs que dans un type ou au premier niveau).
    fn classes_locales(&mut self, n: Node) {
        if est_type(n.kind())
            && n.parent().is_some_and(|p| {
                !matches!(
                    p.kind(),
                    "program"
                        | "class_body"
                        | "interface_body"
                        | "enum_body"
                        | "enum_body_declarations"
                        | "annotation_type_body"
                )
            })
        {
            let nom = self.nom_de(n);
            self.locaux.insert(nom);
        }
        for c in n.named_children(&mut n.walk()) {
            self.classes_locales(c);
        }
    }

    /// Types référencés avec certitude (REQ-025) dans `n` : `portee` = types englobants, `tvars` =
    /// variables de type en vigueur. Saute commentaires, chaînes, annotations, `@GwtIncompatible`.
    fn references(
        &self,
        n: Node,
        portee: &mut Vec<String>,
        tvars: &mut Vec<String>,
        sortie: &mut BTreeSet<String>,
    ) {
        if matches!(
            n.kind(),
            "line_comment"
                | "block_comment"
                | "string_literal"
                | "character_literal"
                | "annotation"
                | "marker_annotation"
                | "import_declaration"
                | "package_declaration"
        ) || a_gwt_incompatible(n, self.texte_src())
        {
            return;
        }
        let nouvelles = if matches!(
            n.kind(),
            "class_declaration"
                | "interface_declaration"
                | "record_declaration"
                | "method_declaration"
                | "constructor_declaration"
        ) {
            variables_de_type(n, self.texte_src())
        } else {
            Vec::new()
        };
        let pousse = nouvelles.len();
        tvars.extend(nouvelles);
        let englobant = genre(n.kind()).is_some();
        if englobant {
            let pere = portee.last().map_or(self.paquet.as_str(), String::as_str);
            let q = qualifier(pere, &self.nom_de(n));
            portee.push(q);
        }
        match n.kind() {
            "type_identifier" | "scoped_type_identifier" => {
                let ecrit: String = self.texte(n).split_whitespace().collect();
                let tete = ecrit.split('.').next().unwrap_or("");
                if !tvars.iter().any(|v| v == tete) && !self.locaux.contains(tete) {
                    self.retenir(&ecrit, portee, sortie);
                }
                if n.kind() == "scoped_type_identifier" {
                    return self.fin_references(englobant, pousse, portee, tvars);
                }
            }
            "method_invocation" | "field_access" => {
                if let Some(chaine) = n.child_by_field_name("object").and_then(|o| self.chaine(o)) {
                    self.qualificatif(&chaine, portee, tvars, sortie);
                }
            }
            _ => {}
        }
        for c in n.named_children(&mut n.walk()) {
            self.references(c, portee, tvars, sortie);
        }
        self.fin_references(englobant, pousse, portee, tvars);
    }

    fn fin_references(
        &self,
        englobant: bool,
        pousse: usize,
        portee: &mut Vec<String>,
        tvars: &mut Vec<String>,
    ) {
        if englobant {
            portee.pop();
        }
        tvars.truncate(tvars.len() - pousse);
    }

    fn retenir(&self, nom: &str, portee: &[String], sortie: &mut BTreeSet<String>) {
        let q = self.resoudre_selon(nom, portee, &HashMap::new(), true);
        if q != INCONNU {
            sortie.insert(q);
        }
    }

    /// Segments d'un nom pointé (`a.b.C`) ; `None` si `n` n'est pas une suite d'identifiants.
    fn chaine(&self, n: Node) -> Option<Vec<String>> {
        match n.kind() {
            "identifier" => Some(vec![self.texte(n).to_string()]),
            "field_access" => {
                let mut segments = self.chaine(n.child_by_field_name("object")?)?;
                segments.push(self.texte(n.child_by_field_name("field")?).to_string());
                Some(segments)
            }
            _ => None,
        }
    }

    /// Le type qui qualifie un appel ou un accès : jusqu'au premier segment en majuscule, sauf si
    /// la tête est une variable, un paramètre ou un champ du fichier, une variable de type ou une
    /// classe locale.
    fn qualificatif(
        &self,
        chaine: &[String],
        portee: &[String],
        tvars: &[String],
        sortie: &mut BTreeSet<String>,
    ) {
        let tete = &chaine[0];
        let Some(i) = chaine
            .iter()
            .position(|s| s.chars().next().is_some_and(char::is_uppercase))
        else {
            return;
        };
        if self.variables.contains(tete) || self.locaux.contains(tete) || tvars.contains(tete) {
            return;
        }
        self.retenir(&chaine[..=i].join("."), portee, sortie);
    }

    /// Type effacé : sans arguments génériques, variables de type remplacées par leur borne.
    fn type_efface(&self, n: Node, portee: &[String], tvars: &HashMap<String, String>) -> String {
        match n.kind() {
            "type_identifier" | "scoped_type_identifier" => {
                self.resoudre(self.texte(n), portee, tvars)
            }
            "generic_type" => n
                .named_children(&mut n.walk())
                .find(|c| matches!(c.kind(), "type_identifier" | "scoped_type_identifier"))
                .map_or(INCONNU.to_string(), |c| self.type_efface(c, portee, tvars)),
            "array_type" => {
                let base = n
                    .child_by_field_name("element")
                    .map_or(INCONNU.to_string(), |c| self.type_efface(c, portee, tvars));
                self.avec_dimensions(base, n)
            }
            "integral_type" | "floating_point_type" | "boolean_type" | "void_type" => {
                self.texte(n).to_string()
            }
            _ => INCONNU.to_string(),
        }
    }

    /// `n` s'écrit comme une variable de type (`E`), dont l'effacement ne dit pas le vrai type.
    fn est_variable(&self, n: Node, tvars: &HashMap<String, String>) -> bool {
        n.kind() == "type_identifier" && tvars.contains_key(self.texte(n))
    }

    /// Ajoute les `[]` du champ `dimensions` de `n` ; un type inconnu reste inconnu.
    fn avec_dimensions(&self, base: String, n: Node) -> String {
        let dims = n
            .child_by_field_name("dimensions")
            .map_or(0, |d| self.texte(d).matches('[').count());
        ajouter_dimensions(base, dims)
    }

    /// Variables de type de `n` (avec celles héritées), effacées vers leur première borne.
    fn variables(
        &self,
        n: Node,
        portee: &[String],
        heritees: &HashMap<String, String>,
    ) -> (Vec<String>, HashMap<String, String>) {
        let mut tvars = heritees.clone();
        let mut noms = Vec::new();
        let Some(params) = n.child_by_field_name("type_parameters") else {
            return (noms, tvars);
        };
        let declarees: Vec<Node> = params
            .named_children(&mut params.walk())
            .filter(|p| p.kind() == "type_parameter")
            .collect();
        for p in &declarees {
            let nom = p
                .named_children(&mut p.walk())
                .find(|c| c.kind() == "type_identifier")
                .map(|c| self.texte(c).to_string())
                .unwrap_or_default();
            tvars.insert(nom.clone(), OBJET.to_string());
            noms.push(nom);
        }
        for (p, nom) in declarees.iter().zip(&noms) {
            let borne = p
                .named_children(&mut p.walk())
                .find(|c| c.kind() == "type_bound")
                .and_then(|b| b.named_child(0))
                .map(|b| self.type_efface(b, portee, &tvars));
            if let Some(b) = borne {
                tvars.insert(nom.clone(), b);
            }
        }
        (noms, tvars)
    }

    fn types_de(
        &self,
        liste: Node,
        portee: &[String],
        tvars: &HashMap<String, String>,
    ) -> Vec<String> {
        let mut cur = liste.walk();
        let mut sortie = Vec::new();
        for c in liste.named_children(&mut cur) {
            if c.kind() == "type_list" {
                sortie.extend(self.types_de(c, portee, tvars));
            } else {
                sortie.push(self.type_efface(c, portee, tvars));
            }
        }
        sortie
    }

    fn declarer(&mut self, n: Node, englobants: &[String], heritees: &HashMap<String, String>) {
        let Some(genre) = genre(n.kind()) else { return };
        let nom_simple = self.nom_de(n);
        let pere = englobants
            .last()
            .cloned()
            .unwrap_or_else(|| self.paquet.clone());
        let nom = qualifier(&pere, &nom_simple);
        let mut portee = englobants.to_vec();
        portee.push(nom.clone());
        let (parametres_type, tvars) = self.variables(n, &portee, heritees);

        let mut t = Type {
            nom: nom.clone(),
            genre,
            parent: None,
            interfaces: Vec::new(),
            parametres_type,
            methodes: Vec::new(),
            constructeurs: Vec::new(),
            champs: Vec::new(),
            imbriques: Vec::new(),
            client: false,
            modules_client: Vec::new(),
            origine: self.origine,
            references: Vec::new(),
        };
        let mut cur = n.walk();
        for c in n.named_children(&mut cur) {
            match c.kind() {
                "superclass" => {
                    t.parent = c
                        .named_child(0)
                        .map(|p| self.type_efface(p, &portee, &tvars));
                }
                "super_interfaces" | "extends_interfaces" => {
                    t.interfaces.extend(self.types_de(c, &portee, &tvars));
                }
                _ => {}
            }
        }
        let corps = n.child_by_field_name("body");
        let mut imbriques = Vec::new();
        for m in corps.map(membres).unwrap_or_default() {
            match m.kind() {
                "method_declaration" => {
                    t.methodes.push(self.methode(m, &portee, &tvars));
                }
                "annotation_type_element_declaration" => {
                    let retour = m
                        .child_by_field_name("type")
                        .map_or(INCONNU.to_string(), |r| {
                            self.type_efface(r, &portee, &tvars)
                        });
                    t.methodes.push(Methode {
                        nom: self.nom_de(m),
                        arite: 0,
                        varargs: false,
                        parametres: Vec::new(),
                        retour,
                        retour_variable: false,
                    });
                }
                "constructor_declaration" => {
                    t.constructeurs.push(self.methode(m, &portee, &tvars));
                }
                "field_declaration" | "constant_declaration" => {
                    self.champs(m, &portee, &tvars, &mut t.champs);
                }
                "enum_constant" => t.champs.push(Champ {
                    nom: self.nom_de(m),
                    type_champ: nom.clone(),
                    variable: false,
                }),
                k if self::genre(k).is_some() => {
                    imbriques.push(qualifier(&nom, &self.nom_de(m)));
                }
                _ => {}
            }
        }
        t.imbriques = imbriques;
        self.types.push(t);
        for m in corps.map(membres).unwrap_or_default() {
            self.declarer(m, &portee, &tvars);
        }
    }

    fn champs(
        &self,
        m: Node,
        portee: &[String],
        tvars: &HashMap<String, String>,
        sortie: &mut Vec<Champ>,
    ) {
        let type_ecrit = m.child_by_field_name("type");
        let base = type_ecrit.map_or(INCONNU.to_string(), |r| self.type_efface(r, portee, tvars));
        let variable = type_ecrit.is_some_and(|r| self.est_variable(r, tvars));
        let mut cur = m.walk();
        for d in m
            .named_children(&mut cur)
            .filter(|d| d.kind() == "variable_declarator")
        {
            sortie.push(Champ {
                nom: self.nom_de(d),
                type_champ: self.avec_dimensions(base.clone(), d),
                variable,
            });
        }
    }

    fn methode(&self, m: Node, portee: &[String], heritees: &HashMap<String, String>) -> Methode {
        let (_, tvars) = self.variables(m, portee, heritees);
        let type_retour = m.child_by_field_name("type");
        let retour_variable = type_retour.is_some_and(|r| self.est_variable(r, &tvars));
        let retour = match type_retour {
            Some(r) => {
                let base = self.type_efface(r, portee, &tvars);
                self.avec_dimensions(base, m)
            }
            None => "void".to_string(),
        };
        let mut parametres = Vec::new();
        let mut varargs = false;
        if let Some(liste) = m.child_by_field_name("parameters") {
            for p in liste.named_children(&mut liste.walk()) {
                match p.kind() {
                    "formal_parameter" => {
                        let base = p
                            .child_by_field_name("type")
                            .map_or(INCONNU.to_string(), |r| self.type_efface(r, portee, &tvars));
                        parametres.push(self.avec_dimensions(base, p));
                    }
                    "spread_parameter" => {
                        varargs = true;
                        let base = p
                            .named_children(&mut p.walk())
                            .find(|c| {
                                !matches!(
                                    c.kind(),
                                    "modifiers"
                                        | "annotation"
                                        | "marker_annotation"
                                        | "variable_declarator"
                                )
                            })
                            .map_or(INCONNU.to_string(), |r| self.type_efface(r, portee, &tvars));
                        parametres.push(ajouter_dimensions(base, 1));
                    }
                    _ => {}
                }
            }
        }
        Methode {
            nom: self.nom_de(m),
            arite: parametres.len(),
            varargs,
            parametres,
            retour,
            retour_variable,
        }
    }
}

fn ajouter_dimensions(base: String, dims: usize) -> String {
    if base == INCONNU {
        base
    } else {
        format!("{base}{}", "[]".repeat(dims))
    }
}

/// Membres d'un corps de type (les constantes d'un enum et leurs déclarations à la suite).
fn membres(corps: Node) -> Vec<Node> {
    let mut sortie = Vec::new();
    for c in corps.named_children(&mut corps.walk()) {
        if c.kind() == "enum_body_declarations" {
            sortie.extend(c.named_children(&mut c.walk()));
        } else {
            sortie.push(c);
        }
    }
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(src: &str) -> Vec<Type> {
        extraire(src, Origine::Projet, &|_| false).types
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC3_nom_declare_par_le_paquet() {
        let d = extraire(
            "package java.lang;\npublic final class String {}",
            Origine::Fork,
            &|_| false,
        );
        assert_eq!(d.paquet, "java.lang");
        assert_eq!(d.types[0].nom, "java.lang.String");
    }

    #[test]
    fn nom_non_resolu_reste_inconnu_et_import_prime() {
        let t = types(
            "package p;\nimport a.b.Un;\nclass C { void m(Un x, Autre y, a.b.Deux z, java.util.List<Un> l) {} }",
        );
        assert_eq!(
            t[0].methodes[0].parametres,
            ["a.b.Un", INCONNU, "a.b.Deux", "java.util.List"]
        );
    }

    #[test]
    fn jokers_ambigus_restent_inconnus() {
        let d = extraire(
            "package p;\nimport a.*;\nimport b.*;\nclass C { void m(X x, Y y) {} }",
            Origine::Projet,
            &|n| matches!(n, "a.X" | "b.X" | "b.Y"),
        );
        assert_eq!(d.types[0].methodes[0].parametres, [INCONNU, "b.Y"]);
    }

    fn refs(src: &str, existe: &[&str]) -> Vec<String> {
        let d = extraire(src, Origine::Projet, &|n| existe.contains(&n));
        d.types[0].references.clone()
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ025_AC3_chaque_position_imbriques_compris_parties_ignorees() {
        let src = "package p;
import a.Parent; import a.Iface; import a.Champ; import a.Param; import a.Retour; import a.Exc;
import a.Cree; import a.Local; import a.Cast; import a.Inst; import a.Prise; import a.Arg;
import a.Dao; import a.Cons; import a.Imb; import a.Com; import a.Chaine; import a.Annot; import a.Ignore;
import a.Gen; import a.Marque;
class C extends Parent implements Iface {
  Champ champ;
  Retour m(Param p) throws Exc {
    Object o = new Cree();
    Local l = null;
    Object c = (Cast) o;
    boolean b = o instanceof Inst;
    try { } catch (Prise e) { }
    java.util.List<Arg> liste = null;
    b.x.Pleinement y = null;
    Dao.trouver();
    int k = Cons.VALEUR;
    String s = \"Chaine\"; // Com
    /* Com */
    return null;
  }
  @Annot(Marque.class) void a() {}
  @a.GwtIncompatible void g() { Ignore.x(); }
  static class Interne { Imb i; void m() { Gen.g(); } }
}";
        let r = refs(src, &[]);
        for attendu in [
            "a.Parent",
            "a.Iface",
            "a.Champ",
            "a.Retour",
            "a.Param",
            "a.Exc",
            "a.Cree",
            "a.Local",
            "a.Cast",
            "a.Inst",
            "a.Prise",
            "a.Arg",
            "java.util.List",
            "b.x.Pleinement",
            "a.Dao",
            "a.Cons",
            "a.Imb",
            "a.Gen",
        ] {
            assert!(r.contains(&attendu.to_string()), "{attendu} manque : {r:?}");
        }
        for interdit in ["a.Com", "a.Chaine", "a.Annot", "a.Ignore", "a.Marque"] {
            assert!(!r.contains(&interdit.to_string()), "{interdit} : {r:?}");
        }
        let mut trie = r.clone();
        trie.sort();
        trie.dedup();
        assert_eq!(r, trie);
        let d = extraire(src, Origine::Projet, &|_| false);
        assert_eq!(d.types.len(), 2);
        assert_eq!(d.types[0].references, d.types[1].references);
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ025_AC4_seules_les_references_certaines() {
        let src = "package p;
import a.*; import b.Simple; import b.Dao;
import b.T; import b.U; import b.Locale; import b.Param; import b.Champ; import b.Variable;
class C<T> {
  Simple s; T t; Joker j; Inconnu u; String str; MemePaquet mp; Autre.Interne ai; Dao dao;
  Interne i;
  <U> void m(U u, Dao Param) {
    class Locale { }
    Locale l = null; Param.x(); Champ.y(); Variable.z(); Dao.ok();
    Simple Variable = null;
  }
  Simple Champ;
  static class Interne { }
}";
        let r = refs(
            src,
            &["a.Joker", "p.MemePaquet", "p.Autre", "java.lang.String"],
        );
        for attendu in [
            "b.Simple",
            "p.MemePaquet",
            "p.C.Interne",
            "b.Dao",
            "p.Autre.Interne",
        ] {
            assert!(r.contains(&attendu.to_string()), "{attendu} manque : {r:?}");
        }
        for interdit in [
            "a.Joker",
            "java.lang.String",
            "Inconnu",
            "b.T",
            "b.U",
            "b.Locale",
            "b.Param",
            "b.Champ",
            "b.Variable",
            "p.Inconnu",
        ] {
            assert!(!r.contains(&interdit.to_string()), "{interdit} : {r:?}");
        }
        assert!(
            !r.iter()
                .any(|n| n.ends_with("Inconnu") || n.contains("Locale"))
        );
    }
}
