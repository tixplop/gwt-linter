//! Diagnostics, règles et rapport (texte ou JSON), code de retour.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Niveau {
    #[serde(rename = "erreur")]
    Erreur,
    #[serde(rename = "avertissement")]
    Avertissement,
}

impl Niveau {
    pub fn libelle(self) -> &'static str {
        match self {
            Niveau::Erreur => "erreur",
            Niveau::Avertissement => "avertissement",
        }
    }
}

/// Règles de vérification, avec leur identifiant stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Regle {
    TypeIndisponible,
    TypeNonClient,
    DependanceNonClient,
    MethodeAbsente,
    ChampAbsent,
    AriteMethode,
    JsniTypeIntrouvable,
    JsniMembreAbsent,
    JsniSignatureInvalide,
    JsniArite,
    SyntaxeInvalide,
    LangageNonSupporte,
    ModuleIntrouvable,
    FichierNonAnalysable,
    AucunModuleEntree,
    SourceVide,
    EntryPointIntrouvable,
    HeritageCyclique,
}

impl Regle {
    pub const TOUTES: [Regle; 18] = [
        Regle::TypeIndisponible,
        Regle::TypeNonClient,
        Regle::DependanceNonClient,
        Regle::MethodeAbsente,
        Regle::ChampAbsent,
        Regle::AriteMethode,
        Regle::JsniTypeIntrouvable,
        Regle::JsniMembreAbsent,
        Regle::JsniSignatureInvalide,
        Regle::JsniArite,
        Regle::SyntaxeInvalide,
        Regle::LangageNonSupporte,
        Regle::ModuleIntrouvable,
        Regle::FichierNonAnalysable,
        Regle::AucunModuleEntree,
        Regle::SourceVide,
        Regle::EntryPointIntrouvable,
        Regle::HeritageCyclique,
    ];

    pub fn identifiant(self) -> &'static str {
        match self {
            Regle::TypeIndisponible => "type-indisponible",
            Regle::TypeNonClient => "type-non-client",
            Regle::DependanceNonClient => "dependance-non-client",
            Regle::MethodeAbsente => "methode-absente",
            Regle::ChampAbsent => "champ-absent",
            Regle::AriteMethode => "arite-methode",
            Regle::JsniTypeIntrouvable => "jsni-type-introuvable",
            Regle::JsniMembreAbsent => "jsni-membre-absent",
            Regle::JsniSignatureInvalide => "jsni-signature-invalide",
            Regle::JsniArite => "jsni-arite",
            Regle::SyntaxeInvalide => "syntaxe-invalide",
            Regle::LangageNonSupporte => "langage-non-supporte",
            Regle::ModuleIntrouvable => "module-introuvable",
            Regle::FichierNonAnalysable => "fichier-non-analysable",
            Regle::AucunModuleEntree => "aucun-module-entree",
            Regle::SourceVide => "source-vide",
            Regle::EntryPointIntrouvable => "entry-point-introuvable",
            Regle::HeritageCyclique => "heritage-cyclique",
        }
    }

    pub fn niveau(self) -> Niveau {
        match self {
            Regle::ModuleIntrouvable
            | Regle::FichierNonAnalysable
            | Regle::AucunModuleEntree
            | Regle::SourceVide
            | Regle::EntryPointIntrouvable
            | Regle::HeritageCyclique => Niveau::Avertissement,
            _ => Niveau::Erreur,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub fichier: String,
    pub ligne: usize,
    pub colonne: usize,
    pub regle: Regle,
    pub message: String,
    /// Niveau qui remplace celui de la règle (code d'une bibliothèque, `--verifier-libs`).
    pub niveau_impose: Option<Niveau>,
}

impl Diagnostic {
    pub fn niveau(&self) -> Niveau {
        self.niveau_impose.unwrap_or_else(|| self.regle.niveau())
    }
}

#[derive(Serialize)]
struct DiagnosticJson<'a> {
    fichier: &'a str,
    ligne: usize,
    colonne: usize,
    niveau: Niveau,
    regle: &'static str,
    message: &'a str,
}

#[derive(Serialize)]
struct RapportJson<'a> {
    diagnostics: Vec<DiagnosticJson<'a>>,
    erreurs: usize,
    avertissements: usize,
}

/// Diagnostics triés par fichier puis position.
#[derive(Debug, Default)]
pub struct Rapport {
    pub diagnostics: Vec<Diagnostic>,
}

impl Rapport {
    pub fn nouveau(mut diagnostics: Vec<Diagnostic>) -> Rapport {
        diagnostics.sort_by(|a, b| {
            (&a.fichier, a.ligne, a.colonne, a.regle, &a.message)
                .cmp(&(&b.fichier, b.ligne, b.colonne, b.regle, &b.message))
        });
        Rapport { diagnostics }
    }

    fn compte(&self, niveau: Niveau) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.niveau() == niveau)
            .count()
    }

    pub fn erreurs(&self) -> usize {
        self.compte(Niveau::Erreur)
    }

    pub fn avertissements(&self) -> usize {
        self.compte(Niveau::Avertissement)
    }

    /// 1 s'il y a au moins une erreur, sinon 0.
    pub fn code_retour(&self) -> i32 {
        i32::from(self.erreurs() > 0)
    }

    pub fn texte(&self) -> String {
        let mut sortie = String::new();
        for d in &self.diagnostics {
            sortie.push_str(&format!(
                "{}:{}:{}: {} [{}] {}\n",
                d.fichier,
                d.ligne,
                d.colonne,
                d.niveau().libelle(),
                d.regle.identifiant(),
                d.message
            ));
        }
        sortie.push_str(&format!(
            "{} erreur(s), {} avertissement(s)\n",
            self.erreurs(),
            self.avertissements()
        ));
        sortie
    }

    pub fn json(&self) -> String {
        let rapport = RapportJson {
            diagnostics: self
                .diagnostics
                .iter()
                .map(|d| DiagnosticJson {
                    fichier: &d.fichier,
                    ligne: d.ligne,
                    colonne: d.colonne,
                    niveau: d.niveau(),
                    regle: d.regle.identifiant(),
                    message: &d.message,
                })
                .collect(),
            erreurs: self.erreurs(),
            avertissements: self.avertissements(),
        };
        serde_json::to_string(&rapport).expect("sérialisation du rapport") + "\n"
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn diag(fichier: &str, ligne: usize, colonne: usize, regle: Regle) -> Diagnostic {
        Diagnostic {
            fichier: fichier.into(),
            ligne,
            colonne,
            regle,
            message: "m".into(),
            niveau_impose: None,
        }
    }

    #[test]
    fn REQ024_AC4_niveau_impose_compte_et_code_retour() {
        let mut d = diag("a/B.java", 1, 1, Regle::TypeIndisponible);
        d.niveau_impose = Some(Niveau::Avertissement);
        let r = Rapport::nouveau(vec![d.clone()]);
        assert_eq!(
            (r.erreurs(), r.avertissements(), r.code_retour()),
            (0, 1, 0)
        );
        assert!(r.texte().contains("avertissement [type-indisponible]"));
        assert!(r.json().contains("\"niveau\":\"avertissement\""));
        d.niveau_impose = Some(Niveau::Erreur);
        let r = Rapport::nouveau(vec![d, diag("a/C.java", 1, 1, Regle::SourceVide)]);
        assert_eq!(
            (r.erreurs(), r.avertissements(), r.code_retour()),
            (1, 1, 1)
        );
    }

    #[test]
    fn REQ012_AC1_AC3_ligne_triee_et_resume() {
        let r = Rapport::nouveau(vec![
            diag("b/B.java", 1, 1, Regle::TypeNonClient),
            diag("a/A.java", 3, 5, Regle::FichierNonAnalysable),
            diag("a/A.java", 2, 9, Regle::MethodeAbsente),
        ]);
        assert_eq!(
            r.texte(),
            "a/A.java:2:9: erreur [methode-absente] m\n\
             a/A.java:3:5: avertissement [fichier-non-analysable] m\n\
             b/B.java:1:1: erreur [type-non-client] m\n\
             2 erreur(s), 1 avertissement(s)\n"
        );
    }

    #[test]
    fn REQ012_AC2_code_retour() {
        assert_eq!(Rapport::nouveau(vec![]).code_retour(), 0);
        let avert = Rapport::nouveau(vec![diag("A.java", 1, 1, Regle::ModuleIntrouvable)]);
        assert_eq!(avert.code_retour(), 0);
        let err = Rapport::nouveau(vec![diag("A.java", 1, 1, Regle::ChampAbsent)]);
        assert_eq!(err.code_retour(), 1);
    }

    #[test]
    fn REQ012_AC4_identifiants_et_niveaux() {
        let attendu = [
            ("type-indisponible", Niveau::Erreur),
            ("type-non-client", Niveau::Erreur),
            ("dependance-non-client", Niveau::Erreur),
            ("methode-absente", Niveau::Erreur),
            ("champ-absent", Niveau::Erreur),
            ("arite-methode", Niveau::Erreur),
            ("jsni-type-introuvable", Niveau::Erreur),
            ("jsni-membre-absent", Niveau::Erreur),
            ("jsni-signature-invalide", Niveau::Erreur),
            ("jsni-arite", Niveau::Erreur),
            ("syntaxe-invalide", Niveau::Erreur),
            ("langage-non-supporte", Niveau::Erreur),
            ("module-introuvable", Niveau::Avertissement),
            ("fichier-non-analysable", Niveau::Avertissement),
            ("aucun-module-entree", Niveau::Avertissement),
            ("source-vide", Niveau::Avertissement),
            ("entry-point-introuvable", Niveau::Avertissement),
            ("heritage-cyclique", Niveau::Avertissement),
        ];
        let obtenu: Vec<_> = Regle::TOUTES
            .iter()
            .map(|r| (r.identifiant(), r.niveau()))
            .collect();
        assert_eq!(obtenu, attendu);
    }

    #[test]
    fn REQ014_AC5_ni_reseau_ni_jvm() {
        let cargo = include_str!("../Cargo.toml");
        for interdit in ["reqwest", "ureq", "hyper", "curl", "isahc", "tokio", "surf"] {
            assert!(!cargo.contains(interdit), "dépendance réseau : {interdit}");
        }
        let mut trouve = Vec::new();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let motif = ["Command", "::new"].concat();
        let reseau = ["std::", "net"].concat();
        let mut fichiers = vec![src];
        while let Some(chemin) = fichiers.pop() {
            if chemin.is_dir() {
                for e in std::fs::read_dir(chemin).unwrap() {
                    fichiers.push(e.unwrap().path());
                }
                continue;
            }
            let texte = std::fs::read_to_string(chemin).unwrap();
            // Le code de test de ce module cite les motifs : on ne lit que le code avant `mod tests`.
            let code = texte.split("#[cfg(test)]").next().unwrap();
            if code.contains(&motif) || code.contains(&reseau) {
                trouve.push(code.len());
            }
        }
        assert!(trouve.is_empty(), "appel de processus ou réseau dans src/");
    }
}
