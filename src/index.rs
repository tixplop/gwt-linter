//! Index des types d'une source de référence (fork, bibliothèque ou projet).

use crate::declarations;
use crate::gwtxml::{self, Module};
use crate::sources::Contenu;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Champ {
    pub nom: String,
    pub type_champ: String,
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
    /// Dans un chemin client d'après les `.gwt.xml` de la même source.
    pub client: bool,
    pub origine: Origine,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub types: BTreeMap<String, Type>,
    /// Noms des modules GWT (`paquet.Nom`) trouvés dans la source.
    #[serde(default)]
    pub modules: BTreeSet<String>,
}

/// Résultat complet de l'indexation d'une source : index, modules lus, paquets déclarés et
/// chemins des fichiers Java en code client.
#[derive(Debug)]
pub struct Construit {
    pub index: Index,
    pub modules: Vec<Module>,
    pub paquets: HashSet<String>,
    pub fichiers_clients: Vec<String>,
}

impl Index {
    pub fn chercher(&self, nom: &str) -> Option<&Type> {
        self.types.get(nom)
    }

    /// Ajoute les types de `autre` ; en cas de nom déjà présent, le type déjà là l'emporte.
    pub fn fusionner(&mut self, autre: Index) {
        for (nom, t) in autre.types {
            self.types.entry(nom).or_insert(t);
        }
        self.modules.extend(autre.modules);
    }

    /// Indexe tous les `.java` de `contenu` ; les `.gwt.xml` donnent l'indication client.
    pub fn construire(contenu: &Contenu, origine: Origine) -> Result<Index, String> {
        Self::construire_complet(contenu, origine).map(|c| c.index)
    }

    /// Comme `construire`, avec aussi les modules, les paquets et les fichiers clients.
    pub fn construire_complet(contenu: &Contenu, origine: Origine) -> Result<Construit, String> {
        let javas: Vec<_> = contenu
            .fichiers
            .iter()
            .filter(|f| f.chemin.ends_with(".java"))
            .collect();
        // Première passe : noms déclarés, pour résoudre les types du même paquet ou de java.lang.
        let mut connus = HashSet::new();
        let mut paquets = HashSet::new();
        for f in &javas {
            let d = declarations::extraire(&f.texte, origine, &|_| false);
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
            index.modules.insert(m.nom());
        }
        let mut fichiers_clients = Vec::new();
        for f in &javas {
            let d = declarations::extraire(&f.texte, origine, &|n| connus.contains(n));
            let client = gwtxml::est_client(&modules, &f.chemin, &d.paquet).is_some();
            if client {
                fichiers_clients.push(f.chemin.clone());
            }
            for mut t in d.types {
                t.client = client;
                match index.types.get(&t.nom) {
                    Some(existant) if existant.client || !client => {}
                    _ => {
                        index.types.insert(t.nom.clone(), t);
                    }
                }
            }
        }
        Ok(Construit {
            index,
            modules,
            paquets,
            fichiers_clients,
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
