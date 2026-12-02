//! Analyse d'un projet : fichiers clients, vérifications, avertissements.

use crate::dependances::Dependances;
use crate::gwtxml::{Module, atteints, couvre, cycle, deduire_paquet, est_client};
use crate::index::{Index, Origine};
use crate::rapport::{Diagnostic, Niveau, Rapport, Regle};
use crate::sources::{self, Contenu};
use crate::verif;
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser, Tree};

/// Ce que voit une vérification : un fichier client analysé et l'index de tout ce qui est connu.
pub struct ContexteFichier<'a> {
    pub chemin: &'a str,
    pub texte: &'a str,
    pub arbre: &'a Tree,
    pub index: &'a Index,
    /// Niveau Java accepté par le fork, s'il est connu.
    pub niveau_java: Option<u32>,
    /// Chaînes vers un type non client ; `None` : la règle `dependance-non-client` est inactive.
    pub dependances: Option<&'a Dependances>,
}

impl ContexteFichier<'_> {
    /// Diagnostic de la règle `regle` à l'octet `octet` du fichier.
    pub fn diagnostic(&self, octet: usize, regle: Regle, message: String) -> Diagnostic {
        let (ligne, colonne) = position(self.texte, octet);
        Diagnostic {
            fichier: self.chemin.to_string(),
            ligne,
            colonne,
            regle,
            message,
            niveau_impose: None,
        }
    }
}

pub type Verification = fn(&ContexteFichier) -> Vec<Diagnostic>;

/// Vérifications appliquées à chaque fichier client.
pub const VERIFICATIONS: &[Verification] = &[
    verif::types::verifier,
    verif::membres::verifier,
    verif::jsni::verifier,
    verif::langage::verifier,
];

/// Position (ligne, colonne, à partir de 1, en caractères) d'un octet du texte.
pub fn position(texte: &str, octet: usize) -> (usize, usize) {
    let avant = &texte[..octet.min(texte.len())];
    let ligne = avant.matches('\n').count() + 1;
    let debut = avant.rfind('\n').map_or(0, |i| i + 1);
    (ligne, avant[debut..].chars().count() + 1)
}

fn premiere_erreur(n: Node) -> Option<usize> {
    if n.is_error() || n.is_missing() {
        return Some(n.start_byte());
    }
    if !n.has_error() {
        return None;
    }
    let mut c = n.walk();
    n.children(&mut c).find_map(premiere_erreur)
}

fn non_analysable(chemin: &str, ligne: usize, colonne: usize) -> Diagnostic {
    Diagnostic {
        fichier: chemin.to_string(),
        ligne,
        colonne,
        regle: Regle::FichierNonAnalysable,
        message: "fichier non analysable".into(),
        niveau_impose: None,
    }
}

fn analyser_fichier(
    chemin: &str,
    texte: &str,
    index: &Index,
    niveau_java: Option<u32>,
    dependances: Option<&Dependances>,
) -> Vec<Diagnostic> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .expect("grammaire Java");
    let Some(arbre) = parser.parse(texte, None) else {
        return vec![non_analysable(chemin, 1, 1)];
    };
    let mut diagnostics = Vec::new();
    if let Some(octet) = premiere_erreur(arbre.root_node()) {
        let (ligne, colonne) = position(texte, octet);
        diagnostics.push(Diagnostic {
            fichier: chemin.to_string(),
            ligne,
            colonne,
            regle: Regle::SyntaxeInvalide,
            message: "erreur de syntaxe".into(),
            niveau_impose: None,
        });
    }
    let ctx = ContexteFichier {
        chemin,
        texte,
        arbre: &arbre,
        index,
        niveau_java,
        dependances,
    };
    for v in VERIFICATIONS {
        diagnostics.extend(v(&ctx));
    }
    diagnostics
}

/// Chemin relatif au projet (séparateur `/`) d'un fichier donné en argument, si il est dans le projet.
fn relatif_au_projet(projet: &Path, fichier: &Path) -> Option<String> {
    let projet = projet.canonicalize().ok()?;
    let reel = fichier
        .canonicalize()
        .or_else(|_| projet.join(fichier).canonicalize())
        .ok()?;
    let relatif = reel.strip_prefix(&projet).ok()?;
    Some(
        relatif
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Vérification du code client des bibliothèques (`--verifier-libs`).
pub struct VerifLibs<'a> {
    /// Les `--lib`, tels que donnés.
    pub libs: &'a [PathBuf],
    /// `--libs-strictes` : diagnostics en erreur au lieu d'avertissement.
    pub strictes: bool,
}

/// Fichiers couverts par un module compté : tous à plat, sinon ceux d'un module atteint.
fn fichiers_clients<'a>(
    fichiers_modules: &'a [(String, Vec<String>)],
    a_plat: bool,
    atteints: &HashSet<String>,
) -> HashSet<&'a String> {
    fichiers_modules
        .iter()
        .filter(|(_, ms)| ms.iter().any(|m| a_plat || atteints.contains(m)))
        .map(|(c, _)| c)
        .collect()
}

/// Chemin affiché d'un fichier d'une bibliothèque : `<lib>!/<interne>` (jar) ou `<lib>/<interne>`.
fn chemin_lib(lib: &Path, dossier: bool, interne: &str) -> String {
    let lib_texte = lib.to_string_lossy();
    if dossier {
        format!("{}/{interne}", lib_texte.trim_end_matches('/'))
    } else {
        format!("{lib_texte}!/{interne}")
    }
}

/// Diagnostics du code client des bibliothèques atteintes, au niveau imposé.
fn analyser_libs(
    verif: &VerifLibs,
    index: &Index,
    a_plat: bool,
    atteints: &HashSet<String>,
    niveau_java: Option<u32>,
) -> Result<Vec<Diagnostic>, String> {
    let niveau = if verif.strictes {
        Niveau::Erreur
    } else {
        Niveau::Avertissement
    };
    let mut diagnostics = Vec::new();
    for lib in verif.libs {
        let dossier = lib.is_dir();
        let contenu = sources::lire(lib)?;
        let construit = Index::construire_complet(&contenu, Origine::Bibliotheque, index)?;
        let clients = fichiers_clients(&construit.fichiers_modules, a_plat, atteints);
        let analyses: Vec<Vec<Diagnostic>> = contenu
            .fichiers
            .par_iter()
            .filter(|f| clients.contains(&f.chemin))
            .map(|f| {
                analyser_fichier(
                    &chemin_lib(lib, dossier, &f.chemin),
                    &f.texte,
                    index,
                    niveau_java,
                    None,
                )
            })
            .collect();
        for mut d in analyses.into_iter().flatten() {
            d.niveau_impose = Some(niveau);
            diagnostics.push(d);
        }
    }
    Ok(diagnostics)
}

/// Analyse le projet. `reference` : index du fork et des bibliothèques. `fichiers` : si non vide,
/// le rapport se limite à ces fichiers. `depart` : modules de départ ; vide, ce sont les modules
/// d'entrée du projet, et sans eux tous les modules comptent comme code client.
pub fn analyser(
    projet: &Path,
    reference: Index,
    fichiers: &[PathBuf],
    niveau_java: Option<u32>,
    depart: &[String],
    verif_libs: Option<VerifLibs>,
) -> Result<Rapport, String> {
    let contenu: Contenu = sources::lire(projet)?;
    let construit = Index::construire_complet(&contenu, Origine::Projet, &reference)?;
    let mut index = reference;
    let modules_connus: HashSet<String> = index
        .modules
        .keys()
        .cloned()
        .chain(construit.modules.iter().map(|m| m.nom()))
        .collect();
    index.fusionner(construit.index);

    let depart: Vec<String> = if depart.is_empty() {
        construit
            .modules
            .iter()
            .filter(|m| m.entree())
            .map(|m| m.nom())
            .collect()
    } else {
        depart.to_vec()
    };
    let a_plat = depart.is_empty();
    let atteints = atteints(&depart, &index.modules);
    if let Some(inconnu) = depart.iter().find(|n| !index.modules.contains_key(*n)) {
        return Err(format!("module introuvable : {inconnu}"));
    }
    if !a_plat {
        for t in index.types.values_mut() {
            t.client = t.modules_client.iter().any(|m| atteints.contains(m));
        }
    }
    // Modules du projet qui comptent : tous à plat, sinon les modules atteints.
    let modules_comptes: Vec<_> = construit
        .modules
        .iter()
        .filter(|m| a_plat || atteints.contains(&m.nom()))
        .cloned()
        .collect();

    let mut diagnostics = Vec::new();
    let limite: Option<HashSet<String>> = (!fichiers.is_empty()).then(|| {
        fichiers
            .iter()
            .filter_map(|f| relatif_au_projet(projet, f))
            .collect()
    });
    let retenu = |chemin: &str| limite.as_ref().is_none_or(|l| l.contains(chemin));

    if a_plat && limite.is_none() {
        diagnostics.push(Diagnostic {
            fichier: ".".into(),
            ligne: 1,
            colonne: 1,
            regle: Regle::AucunModuleEntree,
            message: "aucun module d'entrée : tous les modules comptent comme code client".into(),
            niveau_impose: None,
        });
    }

    if limite.is_none() {
        let mut fichiers_java: Vec<(&str, String)> = construit
            .paquets_fichiers
            .iter()
            .map(|(c, p)| (c.as_str(), p.clone()))
            .collect();
        for chemin in contenu.illisibles.iter().filter(|c| c.ends_with(".java")) {
            let dossier = chemin.rsplit_once('/').map_or("", |(d, _)| d);
            fichiers_java.push((chemin, deduire_paquet(dossier, &construit.paquets)));
        }
        diagnostics.extend(avertissements_gwt_xml(
            &construit.modules,
            &modules_connus,
            &fichiers_java,
            &index,
        ));
    }

    for chemin in contenu.illisibles.iter().filter(|c| c.ends_with(".java")) {
        let dossier = chemin.rsplit_once('/').map_or("", |(d, _)| d);
        let paquet = deduire_paquet(dossier, &construit.paquets);
        if retenu(chemin) && est_client(&modules_comptes, chemin, &paquet).is_some() {
            diagnostics.push(non_analysable(chemin, 1, 1));
        }
    }

    let dependances = Dependances::calculer(&index);
    let clients = fichiers_clients(&construit.fichiers_modules, a_plat, &atteints);
    let a_analyser: Vec<_> = contenu
        .fichiers
        .iter()
        .filter(|f| clients.contains(&f.chemin) && retenu(&f.chemin))
        .collect();
    let index = &index;
    let analyses: Vec<Vec<Diagnostic>> = a_analyser
        .par_iter()
        .map(|f| analyser_fichier(&f.chemin, &f.texte, index, niveau_java, Some(&dependances)))
        .collect();
    diagnostics.extend(analyses.into_iter().flatten());
    if let Some(verif) = verif_libs.filter(|_| limite.is_none()) {
        diagnostics.extend(analyser_libs(
            &verif,
            index,
            a_plat,
            &atteints,
            niveau_java,
        )?);
    }
    Ok(Rapport::nouveau(diagnostics))
}

/// Avertissements portant sur les `.gwt.xml` du projet : `module-introuvable`, `source-vide`,
/// `heritage-cyclique`, `entry-point-introuvable`.
/// `fichiers_java` : chemin et paquet (déclaré ou déduit) de chaque `.java` du projet.
fn avertissements_gwt_xml(
    modules: &[Module],
    modules_connus: &HashSet<String>,
    fichiers_java: &[(&str, String)],
    index: &Index,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for m in modules {
        let chemin = format!("{}{}.gwt.xml", dossier_prefixe(&m.dossier), m.nom_court);
        let avertissement = |(ligne, colonne), regle, message| Diagnostic {
            fichier: chemin.clone(),
            ligne,
            colonne,
            regle,
            message,
            niveau_impose: None,
        };
        for (nom, pos) in m.inherits.iter().zip(&m.positions_inherits) {
            if !modules_connus.contains(nom) {
                diagnostics.push(avertissement(
                    *pos,
                    Regle::ModuleIntrouvable,
                    format!("module hérité introuvable : {nom}"),
                ));
            }
            if let Some(chemin_cycle) = cycle(&m.nom(), nom, &index.modules) {
                diagnostics.push(avertissement(
                    *pos,
                    Regle::HeritageCyclique,
                    format!(
                        "héritage cyclique : {} → {}",
                        m.nom(),
                        chemin_cycle.join(" → ")
                    ),
                ));
            }
        }
        let portee = atteints(&[m.nom()], &index.modules);
        for e in &m.entrees {
            let classe = e.classe.replace('$', ".");
            let message = match index.types.get(&classe) {
                Some(t) if t.origine == Origine::Projet => {
                    if t.modules_client.iter().any(|c| portee.contains(c)) {
                        continue;
                    }
                    format!("classe d'entrée hors chemin client : {}", e.classe)
                }
                _ => format!("classe d'entrée introuvable : {}", e.classe),
            };
            diagnostics.push(avertissement(
                e.position,
                Regle::EntryPointIntrouvable,
                message,
            ));
        }
        for r in &m.regles {
            let Some(pos) = r.position else { continue };
            if !fichiers_java.iter().any(|(c, p)| couvre(m, r, c, p)) {
                diagnostics.push(avertissement(
                    pos,
                    Regle::SourceVide,
                    format!("chemin client vide : {}", r.chemin),
                ));
            }
        }
    }
    diagnostics
}

fn dossier_prefixe(dossier: &str) -> String {
    if dossier.is_empty() {
        String::new()
    } else {
        format!("{dossier}/")
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn position_en_caracteres() {
        assert_eq!(position("ab\néc x", 6), (2, 3));
        assert_eq!(position("a", 0), (1, 1));
    }

    #[test]
    fn REQ015_AC1_premiere_erreur_de_syntaxe() {
        let texte = "class A {\n  int x = ;\n}\n";
        let d = analyser_fichier("A.java", texte, &Index::default(), None, None);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].ligne, d[0].regle), (2, Regle::SyntaxeInvalide));
        assert_eq!(d[0].message, "erreur de syntaxe");
        assert!(analyser_fichier("A.java", "class A {}", &Index::default(), None, None).is_empty());
    }
}
