//! Chaînes de dépendance non client (REQ-025, DEC-006) : pour chaque type client du projet ou
//! d'une bibliothèque, la plus courte suite de types référencés qui mène à un type non client.

use crate::index::{Index, Origine};
use std::collections::{BTreeMap, HashMap, VecDeque};

/// Pour chaque type client avec une chaîne : le type suivant de la chaîne.
#[derive(Debug, Default)]
pub struct Dependances {
    suivant: HashMap<String, String>,
}

impl Dependances {
    /// Parcours en largeur à rebours depuis les types non client. Les références d'un type du fork
    /// ne sont pas suivies ; un nom absent de l'index arrête la chaîne.
    pub fn calculer(index: &Index) -> Dependances {
        let mut inverse: HashMap<&str, Vec<&str>> = HashMap::new();
        for t in index.types.values().filter(|t| t.origine != Origine::Fork) {
            for r in &t.references {
                if index.types.contains_key(r) {
                    inverse.entry(r).or_default().push(&t.nom);
                }
            }
        }
        let mut distance: BTreeMap<&str, usize> = BTreeMap::new();
        let mut file: VecDeque<&str> = VecDeque::new();
        for t in index.types.values().filter(|t| !t.client) {
            distance.insert(&t.nom, 0);
            file.push_back(&t.nom);
        }
        while let Some(n) = file.pop_front() {
            let d = distance[n];
            for p in inverse.get(n).into_iter().flatten() {
                if index.types[*p].client && !distance.contains_key(p) {
                    distance.insert(p, d + 1);
                    file.push_back(p);
                }
            }
        }
        let mut suivant = HashMap::new();
        for (nom, d) in distance.iter().filter(|(_, d)| **d > 0) {
            // Références triées : à distance égale, la première par ordre alphabétique.
            let meilleur = index.types[*nom]
                .references
                .iter()
                .filter(|r| distance.get(r.as_str()).is_some_and(|x| x + 1 == *d))
                .min();
            if let Some(m) = meilleur {
                suivant.insert(nom.to_string(), m.clone());
            }
        }
        Dependances { suivant }
    }

    /// Chaîne de `nom` jusqu'au type non client, `nom` compris ; `None` s'il n'y en a pas.
    pub fn chaine<'a>(&'a self, nom: &'a str) -> Option<Vec<&'a str>> {
        let mut chaine = vec![nom];
        let mut courant = nom;
        while let Some(s) = self.suivant.get(courant) {
            chaine.push(s);
            courant = s;
        }
        (chaine.len() > 1).then_some(chaine)
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::sources::{Contenu, Fichier};

    /// Index d'un projet : `com.acme.client` est client, `com.acme.server` ne l'est pas.
    fn index(classes: &[(&str, &str)]) -> Index {
        let mut fichiers = vec![Fichier {
            chemin: "com/acme/App.gwt.xml".into(),
            texte: "<module><source path=\"client\"/></module>".into(),
        }];
        for (nom, corps) in classes {
            let (paquet, simple) = nom.rsplit_once('.').unwrap();
            fichiers.push(Fichier {
                chemin: format!("{}/{simple}.java", paquet.replace('.', "/")),
                texte: format!("package {paquet};\nclass {simple} {{ {corps} }}"),
            });
        }
        let contenu = Contenu {
            fichiers,
            illisibles: vec![],
        };
        Index::construire_complet(&contenu, Origine::Projet, &Index::default())
            .unwrap()
            .index
    }

    fn chaine(d: &Dependances, nom: &str) -> Option<String> {
        d.chaine(nom).map(|c| c.join(" > "))
    }

    #[test]
    fn REQ025_AC7_la_plus_courte_puis_l_ordre_alphabetique() {
        let i = index(&[
            (
                "com.acme.client.A",
                "com.acme.client.Z z; com.acme.client.B b; com.acme.client.Long l;",
            ),
            ("com.acme.client.B", "com.acme.server.Dao d;"),
            ("com.acme.client.Z", "com.acme.server.Dao d;"),
            ("com.acme.client.Long", "com.acme.client.Plus p;"),
            ("com.acme.client.Plus", "com.acme.server.Dao d;"),
            ("com.acme.server.Dao", ""),
        ]);
        let d = Dependances::calculer(&i);
        assert_eq!(
            chaine(&d, "com.acme.client.A").unwrap(),
            "com.acme.client.A > com.acme.client.B > com.acme.server.Dao"
        );
        assert_eq!(
            chaine(&d, "com.acme.client.Long").unwrap(),
            "com.acme.client.Long > com.acme.client.Plus > com.acme.server.Dao"
        );
        // Un type non client n'a pas de chaîne.
        assert_eq!(chaine(&d, "com.acme.server.Dao"), None);
    }

    #[test]
    fn REQ025_AC7_un_cycle_se_termine_sans_chaine() {
        let i = index(&[
            ("com.acme.client.A", "com.acme.client.B b;"),
            ("com.acme.client.B", "com.acme.client.C c;"),
            ("com.acme.client.C", "com.acme.client.B b;"),
        ]);
        let d = Dependances::calculer(&i);
        assert_eq!(chaine(&d, "com.acme.client.A"), None);
        assert_eq!(chaine(&d, "com.acme.client.B"), None);
    }

    #[test]
    fn REQ025_AC5_les_references_d_un_type_du_fork_ne_sont_pas_suivies() {
        let mut i = index(&[
            ("com.acme.client.F", "com.acme.server.Dao d;"),
            ("com.acme.client.A", "com.acme.client.F f;"),
            ("com.acme.server.Dao", ""),
        ]);
        i.types.get_mut("com.acme.client.F").unwrap().origine = Origine::Fork;
        let d = Dependances::calculer(&i);
        assert_eq!(chaine(&d, "com.acme.client.F"), None);
        assert_eq!(chaine(&d, "com.acme.client.A"), None);
    }

    #[test]
    fn REQ025_AC5_un_type_du_fork_non_client_termine_la_chaine() {
        let mut i = index(&[
            ("com.acme.client.A", "com.acme.server.Dao d;"),
            ("com.acme.server.Dao", ""),
        ]);
        i.types.get_mut("com.acme.server.Dao").unwrap().origine = Origine::Fork;
        let d = Dependances::calculer(&i);
        assert_eq!(
            chaine(&d, "com.acme.client.A").unwrap(),
            "com.acme.client.A > com.acme.server.Dao"
        );
    }
}
