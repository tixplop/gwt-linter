//! Index des types d'une source de référence (fork, bibliothèque ou projet).

use crate::declarations;
use crate::gwtxml::{self, Module};
use crate::sources::Contenu;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

/// Type dont le nom n'a pas pu être résolu sûrement : aucun signalement ne doit s'y fonder.
pub const INCONNU: &str = "?";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Genre {
    Classe,
    Interface,
    Enum,
    Annotation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origine {
    Fork,
    Bibliotheque,
    Projet,
}

/// Méthode ou constructeur (pour un constructeur : `nom` = nom simple du type, `retour` = `void`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Methode {
    pub nom: String,
    pub arite: usize,
    pub varargs: bool,
    /// Types des paramètres après effacement des génériques (le dernier est `T[]` si varargs).
    pub parametres: Vec<String>,
    pub retour: String,
    /// Le type de retour écrit est une variable de type (`E`) : `retour` n'est que son effacement.
    pub retour_variable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Champ {
    pub nom: String,
    pub type_champ: String,
    /// Le type écrit est une variable de type : `type_champ` n'est que son effacement.
    pub variable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Type {
    /// Nom qualifié (`java.lang.String`, `a.B.C` pour un type imbriqué).
    pub nom: String,
    pub genre: Genre,
    /// Classe parente.
    pub parent: Option<String>,
    pub interfaces: Vec<String>,
    pub parametres_type: Vec<String>,
    pub methodes: Vec<Methode>,
    pub constructeurs: Vec<Methode>,
    pub champs: Vec<Champ>,
    /// Noms qualifiés des types imbriqués directs.
    pub imbriques: Vec<String>,
    /// Dans un chemin client : à l'indexation, d'après les `.gwt.xml` de la même source (au moins un
    /// module) ; `projet::analyser` le recalcule d'après les modules atteints.
    pub client: bool,
    /// Modules de la même source dont un chemin client couvre ce type.
    pub modules_client: Vec<String>,
    pub origine: Origine,
    /// Types que tout le fichier référence avec certitude (REQ-025), imbriqués compris : noms
    /// qualifiés triés, sans doublon ; même liste pour chaque type du fichier.
    #[serde(default)]
    pub references: Vec<String>,
}

/// Résultat d'une recherche de membre : `Incertain` si un parent est inconnu de l'index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recherche {
    Trouve,
    Absent,
    Incertain,
}

impl Methode {
    /// Accepte `n` arguments : arité exacte, ou au moins `paramètres - 1` pour un varargs.
    pub fn accepte(&self, n: usize) -> bool {
        if self.varargs {
            n + 1 >= self.arite
        } else {
            n == self.arite
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub types: BTreeMap<String, Type>,
    /// Modules GWT (`paquet.Nom`) trouvés dans la source, avec les modules qu'ils héritent.
    pub modules: BTreeMap<String, Vec<String>>,
}

/// Résultat complet de l'indexation d'une source : index, modules lus, paquets déclarés et
/// modules couvrant chaque fichier Java.
#[derive(Debug)]
pub struct Construit {
    pub index: Index,
    pub modules: Vec<Module>,
    pub paquets: HashSet<String>,
    /// Chemin de chaque fichier Java avec les modules du projet dont un chemin client le couvre.
    pub fichiers_modules: Vec<(String, Vec<String>)>,
    /// Chemin de chaque fichier Java lisible avec le paquet qu'il déclare.
    pub paquets_fichiers: Vec<(String, String)>,
}

impl Index {
    pub fn chercher(&self, nom: &str) -> Option<&Type> {
        self.types.get(nom)
    }

    /// Cherche dans `depart`, ses parents et ses interfaces (avec `Object` et, pour un enum,
    /// `Enum` implicites s'ils sont dans l'index) un type dont `trouve` est vrai.
    fn chercher_dans_chaine(&self, depart: &str, trouve: &dyn Fn(&Type) -> bool) -> Recherche {
        let mut vus = HashSet::new();
        let mut a_voir = vec![depart.to_string()];
        let mut incertain = false;
        while let Some(nom) = a_voir.pop() {
            if !vus.insert(nom.clone()) {
                continue;
            }
            let Some(t) = self.types.get(&nom) else {
                incertain = true;
                continue;
            };
            if trouve(t) {
                return Recherche::Trouve;
            }
            a_voir.extend(t.parent.iter().chain(&t.interfaces).cloned());
            let implicites = [
                (t.genre == Genre::Enum).then_some("java.lang.Enum"),
                Some("java.lang.Object"),
            ];
            a_voir.extend(
                implicites
                    .into_iter()
                    .flatten()
                    .filter(|n| self.types.contains_key(*n))
                    .map(String::from),
            );
        }
        if incertain {
            Recherche::Incertain
        } else {
            Recherche::Absent
        }
    }

    /// Méthode `nom` (de `arite` arguments si donnée) dans `type_nom` et ses parents ;
    /// `values()` et `valueOf(String)` sont implicites sur un enum.
    pub fn chercher_methode(&self, type_nom: &str, nom: &str, arite: Option<usize>) -> Recherche {
        self.chercher_dans_chaine(type_nom, &|t| {
            let implicite = t.genre == Genre::Enum
                && match nom {
                    "values" => arite.is_none_or(|n| n == 0),
                    "valueOf" => arite.is_none_or(|n| n == 1),
                    _ => false,
                };
            implicite
                || t.methodes
                    .iter()
                    .any(|m| m.nom == nom && arite.is_none_or(|n| m.accepte(n)))
        })
    }

    /// Méthode `nom` dont les types de paramètres effacés sont `signature` (types qualifiés,
    /// tableaux notés `[]`), dans `type_nom` et ses parents ; un paramètre non résolu dans l'index
    /// est supposé convenir (`Trouve`).
    pub fn chercher_signature(&self, type_nom: &str, nom: &str, signature: &[String]) -> Recherche {
        self.chercher_dans_chaine(type_nom, &|t| {
            t.methodes
                .iter()
                .any(|m| m.nom == nom && self.parametres_conviennent(&m.parametres, signature))
        })
    }

    /// Constructeur de `type_nom` de paramètres `signature` ; une classe sans constructeur écrit
    /// a le constructeur par défaut sans paramètre.
    pub fn chercher_constructeur(&self, type_nom: &str, signature: &[String]) -> Recherche {
        let Some(t) = self.types.get(type_nom) else {
            return Recherche::Incertain;
        };
        if t.constructeurs.is_empty() && t.genre == Genre::Classe {
            return if signature.is_empty() {
                Recherche::Trouve
            } else {
                Recherche::Absent
            };
        }
        if t.constructeurs
            .iter()
            .any(|c| self.parametres_conviennent(&c.parametres, signature))
        {
            Recherche::Trouve
        } else {
            Recherche::Absent
        }
    }

    fn parametres_conviennent(&self, declares: &[String], signature: &[String]) -> bool {
        fn base(t: &str) -> (&str, usize) {
            let b = t.trim_end_matches("[]");
            (b, (t.len() - b.len()) / 2)
        }
        const PRIMITIFS: [&str; 8] = [
            "boolean", "byte", "char", "short", "int", "long", "float", "double",
        ];
        declares.len() == signature.len()
            && declares.iter().zip(signature).all(|(d, s)| {
                let ((bd, nd), (_, ns)) = (base(d), base(s));
                d == s
                    || bd == INCONNU
                    || (nd == ns && !PRIMITIFS.contains(&bd) && !self.types.contains_key(bd))
            })
    }

    /// Type de retour (nom qualifié) commun à toutes les méthodes `nom` de `arite` arguments de
    /// `type_nom` et de ses parents ; `None` si une surcharge diffère, si le retour est une variable
    /// de type, ou si un parent est inconnu (une surcharge pourrait s'y cacher).
    pub fn retour_methode(&self, type_nom: &str, nom: &str, arite: usize) -> Option<String> {
        let vus = RefCell::new(Vec::new());
        let certain = self.chercher_dans_chaine(type_nom, &|t| {
            let retours = t
                .methodes
                .iter()
                .filter(|m| m.nom == nom && m.accepte(arite))
                .map(|m| (m.retour.clone(), m.retour_variable));
            vus.borrow_mut().extend(retours);
            false
        }) == Recherche::Absent;
        let vus = vus.into_inner();
        let (retour, variable) = vus.first()?.clone();
        (certain && !variable && vus.iter().all(|v| *v == (retour.clone(), false)))
            .then_some(retour)
    }

    /// Type (nom qualifié) du champ `nom` de `type_nom` ou de ses parents ; `None` si absent ou si
    /// le type écrit est une variable de type.
    pub fn type_du_champ(&self, type_nom: &str, nom: &str) -> Option<String> {
        let champ = RefCell::new(None);
        self.chercher_dans_chaine(type_nom, &|t| {
            let c = t.champs.iter().find(|c| c.nom == nom);
            *champ.borrow_mut() = c.cloned();
            c.is_some()
        });
        champ
            .into_inner()
            .filter(|c| !c.variable)
            .map(|c| c.type_champ)
    }

    /// Champ `nom` dans `type_nom` et ses parents.
    pub fn chercher_champ(&self, type_nom: &str, nom: &str) -> Recherche {
        self.chercher_dans_chaine(type_nom, &|t| t.champs.iter().any(|c| c.nom == nom))
    }

    /// Ajoute les types de `autre` ; en cas de nom déjà présent, le type déjà là l'emporte.
    pub fn fusionner(&mut self, autre: Index) {
        for (nom, t) in autre.types {
            self.types.entry(nom).or_insert(t);
        }
        for (nom, herites) in autre.modules {
            self.modules.entry(nom).or_insert(herites);
        }
    }

    /// Indexe tous les `.java` de `contenu` ; les `.gwt.xml` donnent l'indication client.
    pub fn construire(contenu: &Contenu, origine: Origine) -> Result<Index, String> {
        Self::construire_complet(contenu, origine, &Index::default()).map(|c| c.index)
    }

    /// Comme `construire`, avec aussi les modules, les paquets et les fichiers clients ;
    /// `reference` (fork, bibliothèques) aide à résoudre les types écrits dans la source.
    pub fn construire_complet(
        contenu: &Contenu,
        origine: Origine,
        reference: &Index,
    ) -> Result<Construit, String> {
        let javas: Vec<_> = contenu
            .fichiers
            .iter()
            .filter(|f| f.chemin.ends_with(".java"))
            .collect();
        // Première passe : noms déclarés, pour résoudre les types du même paquet ou de java.lang.
        let mut connus = HashSet::new();
        let mut paquets = HashSet::new();
        // Parallèle : tenir la limite de 5 s de REQ-016 (5,05 s en séquentiel sur 500 000 lignes).
        let declares: Vec<_> = javas
            .par_iter()
            .map(|f| declarations::extraire_noms(&f.texte, origine))
            .collect();
        for d in declares {
            paquets.insert(d.paquet);
            connus.extend(d.types.into_iter().map(|t| t.nom));
        }
        let modules: Vec<Module> = contenu
            .fichiers
            .iter()
            .filter(|f| f.chemin.ends_with(".gwt.xml"))
            .map(|f| gwtxml::lire_module(&f.chemin, &f.texte, &paquets))
            .collect::<Result<_, _>>()?;
        let mut index = Index::default();
        for m in &modules {
            index.modules.insert(m.nom(), m.inherits.clone());
        }
        let mut fichiers_modules = Vec::new();
        let mut paquets_fichiers = Vec::new();
        // Parallèle : même raison (REQ-016).
        let analyses: Vec<_> = javas
            .par_iter()
            .map(|f| {
                (
                    f,
                    declarations::extraire(&f.texte, origine, &|n| {
                        connus.contains(n) || reference.chercher(n).is_some()
                    }),
                )
            })
            .collect();
        for (f, d) in analyses {
            let couvrants: Vec<String> = modules
                .iter()
                .filter(|m| {
                    gwtxml::est_client(std::slice::from_ref(m), &f.chemin, &d.paquet).is_some()
                })
                .map(Module::nom)
                .collect();
            let client = !couvrants.is_empty();
            for mut t in d.types {
                t.client = client;
                t.modules_client = couvrants.clone();
                match index.types.get_mut(&t.nom) {
                    Some(existant) if existant.client && client => {
                        for m in &couvrants {
                            if !existant.modules_client.contains(m) {
                                existant.modules_client.push(m.clone());
                            }
                        }
                    }
                    Some(existant) if existant.client || !client => {}
                    _ => {
                        index.types.insert(t.nom.clone(), t);
                    }
                }
            }
            paquets_fichiers.push((f.chemin.clone(), d.paquet));
            fichiers_modules.push((f.chemin.clone(), couvrants));
        }
        Ok(Construit {
            index,
            modules,
            paquets,
            fichiers_modules,
            paquets_fichiers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources;
    use std::path::PathBuf;

    fn mini_fork() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork")
    }

    fn index_mini() -> Index {
        let c = sources::lire(&mini_fork()).unwrap();
        Index::construire(&c, Origine::Fork).unwrap()
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC1_types_membres_et_heritage() {
        let i = index_mini();
        let w = i.chercher("com.google.gwt.user.client.Widget").unwrap();
        assert_eq!(w.genre, Genre::Classe);
        assert_eq!(w.parametres_type, ["T"]);
        assert_eq!(
            w.parent.as_deref(),
            Some("com.google.gwt.user.client.Window")
        );
        assert_eq!(w.interfaces, ["java.util.List", "java.lang.Runnable"]);
        assert_eq!(
            w.imbriques,
            [
                "com.google.gwt.user.client.Widget.Etat",
                "com.google.gwt.user.client.Widget.Marque",
                "com.google.gwt.user.client.Widget.Interne",
            ]
        );
        let champs: Vec<_> = w
            .champs
            .iter()
            .map(|c| (c.nom.as_str(), c.type_champ.as_str()))
            .collect();
        assert_eq!(
            champs,
            [("nom", "java.lang.String"), ("tab", "java.lang.String[]")]
        );
        assert_eq!(w.constructeurs.len(), 2);
        assert_eq!(w.constructeurs[1].parametres, ["java.lang.String", "int"]);
        let m = |n: &str| w.methodes.iter().find(|m| m.nom == n).unwrap();
        let fmt = m("formater");
        assert_eq!((fmt.arite, fmt.varargs), (2, true));
        assert_eq!(fmt.parametres, ["java.lang.String", "java.lang.Object[]"]);
        assert_eq!(fmt.retour, "java.lang.String");
        let ajout = m("ajouter");
        assert_eq!(ajout.parametres, ["java.util.List", "java.lang.Comparable"]);
        assert_eq!(ajout.retour, "java.lang.Object");
        let inc = m("inconnu");
        assert_eq!(inc.parametres, [INCONNU]);
        assert_eq!(m("brut").parametres, ["int[][]"]);
        let etat = i
            .chercher("com.google.gwt.user.client.Widget.Etat")
            .unwrap();
        assert_eq!(etat.genre, Genre::Enum);
        assert_eq!(
            etat.champs
                .iter()
                .map(|c| c.nom.as_str())
                .collect::<Vec<_>>(),
            ["ACTIF", "INACTIF"]
        );
        let marque = i
            .chercher("com.google.gwt.user.client.Widget.Marque")
            .unwrap();
        assert_eq!(marque.genre, Genre::Annotation);
        assert_eq!(marque.methodes[0].nom, "valeur");
        let interne = i
            .chercher("com.google.gwt.user.client.Widget.Interne")
            .unwrap();
        assert_eq!(interne.genre, Genre::Classe);
        assert_eq!(
            interne.methodes[0].retour,
            "com.google.gwt.user.client.Widget.Etat"
        );
        let l = i.chercher("java.util.List").unwrap();
        assert_eq!(l.genre, Genre::Interface);
        assert_eq!(l.methodes[0].nom, "size");
        assert!(i.chercher("com.google.gwt.dev.Compiler").is_some());
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC3_super_source_sous_son_nom_declare() {
        let i = index_mini();
        assert_eq!(
            i.chercher("java.lang.String").unwrap().nom,
            "java.lang.String"
        );
        assert!(i.types.keys().all(|n| !n.contains("emul")));
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC4_indication_client() {
        let i = index_mini();
        let client = |n: &str| i.chercher(n).unwrap().client;
        assert!(client("java.lang.String"));
        assert!(client("com.google.gwt.user.client.Window"));
        assert!(client("com.google.gwt.user.client.Widget.Etat"));
        assert!(!client("com.google.gwt.dev.Compiler"));
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC4_modules_couvrant_chaque_type_et_heritage() {
        let i = index_mini();
        let couvert = |n: &str| i.chercher(n).unwrap().modules_client.clone();
        assert_eq!(couvert("java.lang.String"), ["com.google.gwt.emul.JRE"]);
        assert_eq!(
            couvert("com.google.gwt.user.client.Window"),
            ["com.google.gwt.user.User"]
        );
        assert!(couvert("com.google.gwt.dev.Compiler").is_empty());
        assert_eq!(
            i.modules["com.google.gwt.user.User"],
            ["com.google.gwt.emul.JRE"]
        );
        assert!(i.modules["com.google.gwt.emul.JRE"].is_empty());
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ001_AC4_doublon_reunit_les_modules_des_declarations_clientes() {
        let contenu = |fichiers: &[(&str, &str)]| Contenu {
            fichiers: fichiers
                .iter()
                .map(|(c, t)| sources::Fichier {
                    chemin: c.to_string(),
                    texte: t.to_string(),
                })
                .collect(),
            illisibles: Vec::new(),
        };
        let c = contenu(&[
            ("a/M1.gwt.xml", "<module><source path=\"c\"/></module>"),
            ("a/M2.gwt.xml", "<module><source path=\"c\"/></module>"),
            ("a/c/X.java", "package a.c; public class X {}"),
        ]);
        let i = Index::construire(&c, Origine::Fork).unwrap();
        assert_eq!(
            i.chercher("a.c.X").unwrap().modules_client,
            ["a.M1", "a.M2"]
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ009_AC1_AC2_AC4_recherche_parents_arite_et_inconnu() {
        let mut i = index_mini();
        let w = "com.google.gwt.user.client.Widget";
        assert_eq!(i.chercher_methode(w, "alert", None), Recherche::Trouve);
        assert_eq!(i.chercher_methode(w, "size", Some(0)), Recherche::Trouve);
        assert_eq!(i.chercher_methode(w, "absente", None), Recherche::Absent);
        assert_eq!(i.chercher_champ(w, "nom"), Recherche::Trouve);
        assert_eq!(i.chercher_champ(w, "zut"), Recherche::Absent);
        // varargs : formater(String, Object...) accepte 1 argument ou plus, pas 0.
        assert_eq!(
            i.chercher_methode(w, "formater", Some(1)),
            Recherche::Trouve
        );
        assert_eq!(
            i.chercher_methode(w, "formater", Some(5)),
            Recherche::Trouve
        );
        assert_eq!(
            i.chercher_methode(w, "formater", Some(0)),
            Recherche::Absent
        );
        let etat = format!("{w}.Etat");
        assert_eq!(
            i.chercher_methode(&etat, "values", Some(0)),
            Recherche::Trouve
        );
        assert_eq!(
            i.chercher_methode(&etat, "valueOf", Some(1)),
            Recherche::Trouve
        );
        assert_eq!(
            i.chercher_methode(&etat, "valueOf", Some(2)),
            Recherche::Absent
        );
        assert_eq!(i.chercher_champ(&etat, "ACTIF"), Recherche::Trouve);
        // Parent inconnu : incertain, sauf si trouvé avant.
        let mut t = i.chercher("java.lang.Runnable").unwrap().clone();
        t.nom = "x.Fils".into();
        t.parent = Some("y.Inconnu".into());
        t.methodes.clear();
        i.types.insert(t.nom.clone(), t);
        assert_eq!(
            i.chercher_methode("x.Fils", "m", None),
            Recherche::Incertain
        );
        assert_eq!(i.chercher_champ("x.Fils", "m"), Recherche::Incertain);
        assert_eq!(
            i.chercher_methode("z.Absent", "m", None),
            Recherche::Incertain
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn REQ009_AC1_object_et_enum_implicites() {
        let mut i = index_mini();
        let mut o = i.chercher("java.lang.Object").unwrap().clone();
        o.methodes.push(Methode {
            nom: "toString".into(),
            arite: 0,
            varargs: false,
            parametres: vec![],
            retour: "java.lang.String".into(),
            retour_variable: false,
        });
        i.types.insert(o.nom.clone(), o);
        let mut e = i.chercher("java.lang.Object").unwrap().clone();
        e.nom = "java.lang.Enum".into();
        e.methodes[0].nom = "ordinal".into();
        i.types.insert(e.nom.clone(), e);
        let w = "com.google.gwt.user.client.Widget";
        assert_eq!(
            i.chercher_methode(w, "toString", Some(0)),
            Recherche::Trouve
        );
        let etat = format!("{w}.Etat");
        assert_eq!(
            i.chercher_methode(&etat, "ordinal", None),
            Recherche::Trouve
        );
        assert_eq!(i.chercher_methode(w, "ordinal", None), Recherche::Absent);
        assert_eq!(
            i.chercher_methode("java.util.List", "toString", None),
            Recherche::Trouve
        );
    }

    #[test]
    fn fusion_premier_gagnant() {
        let mut a = index_mini();
        let mut b = Index::default();
        let mut t = a.chercher("java.lang.String").unwrap().clone();
        t.origine = Origine::Bibliotheque;
        b.types.insert(t.nom.clone(), t);
        a.fusionner(b);
        assert_eq!(
            a.chercher("java.lang.String").unwrap().origine,
            Origine::Fork
        );
    }
}
