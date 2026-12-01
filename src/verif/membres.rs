//! Règles `methode-absente`, `champ-absent` et `arite-methode` sur `Type.m(…)`, `Type.CHAMP`
//! et `import static`.

use super::parcourir;
use super::portee::{Portee, Resolution};
use super::types::aplatir;
use crate::declarations::lire_import;
use crate::index::{Origine, Recherche, Type};
use crate::projet::ContexteFichier;
use crate::rapport::{Diagnostic, Regle};
use tree_sitter::Node;

struct Etat<'c> {
    ctx: &'c ContexteFichier<'c>,
    diagnostics: Vec<Diagnostic>,
}

/// « du fork » seulement si le type vient du fork.
fn complement(t: &Type) -> &'static str {
    if t.origine == Origine::Fork {
        " du fork"
    } else {
        ""
    }
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

impl Etat<'_> {
    fn signaler(&mut self, octet: usize, regle: Regle, message: String) {
        self.diagnostics
            .push(self.ctx.diagnostic(octet, regle, message));
    }

    /// Type client désigné par un qualificatif `A`, `a.b.C` ou `C.Imbrique`, avec son écriture.
    fn type_de<'a>(&self, p: &Portee<'a>, objet: Node) -> Option<(String, &'a Type)> {
        let segments = aplatir(objet, self.ctx.texte)?;
        let tete = segments[0];
        if p.variables.contains(tete) || p.champ_herite(tete) {
            return None;
        }
        let ecrit = segments.join(".");
        match p.resoudre(&ecrit) {
            Resolution::Type(t) if t.client => Some((ecrit, t)),
            _ => None,
        }
    }

    fn appel(&mut self, p: &Portee, n: Node) {
        let (Some(objet), Some(nom), Some(args)) = (
            n.child_by_field_name("object"),
            n.child_by_field_name("name"),
            n.child_by_field_name("arguments"),
        ) else {
            return;
        };
        let Some((ecrit, t)) = self.type_de(p, objet) else {
            return;
        };
        let nom = nom.utf8_text(self.ctx.texte.as_bytes()).unwrap_or("");
        let nb = args
            .named_children(&mut args.walk())
            .filter(|c| !c.is_extra())
            .count();
        let index = p.index;
        if index.chercher_methode(&t.nom, nom, None) == Recherche::Absent {
            self.signaler(
                objet.start_byte(),
                Regle::MethodeAbsente,
                format!("méthode absente{} : {ecrit}.{nom}", complement(t)),
            );
        } else if index.chercher_methode(&t.nom, nom, Some(nb)) == Recherche::Absent {
            self.signaler(
                objet.start_byte(),
                Regle::AriteMethode,
                format!(
                    "aucune surcharge de {ecrit}.{nom} ne prend {nb} argument{}",
                    pluriel(nb)
                ),
            );
        }
    }

    fn acces(&mut self, p: &Portee, n: Node) {
        let (Some(objet), Some(champ)) = (
            n.child_by_field_name("object"),
            n.child_by_field_name("field"),
        ) else {
            return;
        };
        if champ.kind() != "identifier" {
            return;
        }
        let Some((ecrit, t)) = self.type_de(p, objet) else {
            return;
        };
        let nom = champ.utf8_text(self.ctx.texte.as_bytes()).unwrap_or("");
        if p.index.chercher_champ(&t.nom, nom) == Recherche::Absent
            && !matches!(
                p.resoudre(&format!("{ecrit}.{nom}")),
                Resolution::Type(_) | Resolution::Incertain
            )
        {
            self.signaler(
                objet.start_byte(),
                Regle::ChampAbsent,
                format!("champ absent{} : {ecrit}.{nom}", complement(t)),
            );
        }
    }

    fn import_statique(&mut self, p: &Portee, n: Node) {
        let Some(i) = lire_import(n, self.ctx.texte.as_bytes()) else {
            return;
        };
        let Some((proprietaire, nom)) = i.nom.rsplit_once('.').filter(|_| i.statique && !i.joker)
        else {
            return;
        };
        let Resolution::Type(t) = p.qualifie(&proprietaire.split('.').collect::<Vec<_>>()) else {
            return;
        };
        let absent = t.client
            && p.index.chercher_methode(&t.nom, nom, None) == Recherche::Absent
            && p.index.chercher_champ(&t.nom, nom) == Recherche::Absent
            && matches!(
                p.qualifie(&i.nom.split('.').collect::<Vec<_>>()),
                Resolution::Absent
            );
        if absent {
            self.signaler(
                i.debut,
                Regle::MethodeAbsente,
                format!("méthode absente{} : {}", complement(t), i.nom),
            );
        }
    }
}

pub fn verifier(ctx: &ContexteFichier) -> Vec<Diagnostic> {
    let mut etat = Etat {
        ctx,
        diagnostics: Vec::new(),
    };
    parcourir(ctx, &mut |n, p| match n.kind() {
        "method_invocation" => etat.appel(p, n),
        "field_access" => etat.acces(p, n),
        "import_declaration" => etat.import_statique(p, n),
        _ => {}
    });
    etat.diagnostics
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::index::Index;
    use crate::sources::{Contenu, Fichier};
    use crate::verif::types::tests::mini;

    /// Vérifie `texte` (paquet `com.acme.client`) avec le mini fork plus `autres` fichiers du projet.
    fn verifier_texte(texte: &str, autres: &[(&str, &str)]) -> Vec<(usize, Regle, String)> {
        let contenu = Contenu {
            fichiers: autres
                .iter()
                .map(|(c, t)| Fichier {
                    chemin: (*c).into(),
                    texte: (*t).into(),
                })
                .chain([Fichier {
                    chemin: "com/acme/App.gwt.xml".into(),
                    texte: "<module/>".into(),
                }])
                .collect(),
            illisibles: vec![],
        };
        let mut index = mini();
        index.fusionner(Index::construire(&contenu, Origine::Projet).unwrap());
        let texte = format!("package com.acme.client;\n{texte}");
        crate::verif::types::tests::verifier_dans(verifier, index, &texte)
            .into_iter()
            .map(|(l, _, r, m)| (l, r, m))
            .collect()
    }

    const OUTILS: (&str, &str) = (
        "com/acme/client/Outils.java",
        "package com.acme.client;
public class Outils extends Inconnu { public static int a() { return 0; } public static int B; }",
    );

    #[test]
    fn REQ007_AC1_methode_absente_du_fork() {
        let d = verifier_texte(
            "class A { void m() { String.format(\"%d\", 1); int n = String.length(); } }",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].1, Regle::MethodeAbsente);
        assert_eq!(d[0].2, "méthode absente du fork : String.format");
    }

    #[test]
    fn REQ007_AC2_champ_absent_du_fork() {
        let d = verifier_texte(
            "class A { int a = Integer.MAX_VALUE; String s = com.google.gwt.user.client.Widget.Etat.ACTIF; Object o = Outer.this.x; }",
            &[(
                "com/acme/client/Integer.java",
                "package com.acme.client; class Integer {}",
            )],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].1, Regle::ChampAbsent);
        assert_eq!(d[0].2, "champ absent : Integer.MAX_VALUE");
        // Type du fork (le mini fork n'a pas d'Integer) : message « du fork ».
        let d = verifier_texte(
            "class A { int a = com.google.gwt.user.client.Widget.MAX; }",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(
            d[0].2,
            "champ absent du fork : com.google.gwt.user.client.Widget.MAX"
        );
    }

    #[test]
    fn REQ007_AC3_type_du_projet_sans_du_fork() {
        let d = verifier_texte(
            "class A { void m() { Outils.calcul(); int x = Outils.CH; int y = Outils.a(); } }",
            &[(
                "com/acme/client/Outils.java",
                "package com.acme.client; public class Outils { public static int a() { return 0; } }",
            )],
        );
        let msgs: Vec<_> = d.iter().map(|x| x.2.as_str()).collect();
        assert_eq!(
            msgs,
            [
                "méthode absente : Outils.calcul",
                "champ absent : Outils.CH"
            ]
        );
    }

    #[test]
    fn REQ007_AC4_import_statique() {
        let d = verifier_texte(
            "import static java.lang.String.length;
import static java.lang.String.max;
import static com.google.gwt.user.client.Widget.Etat;
import static com.google.gwt.user.client.Widget.nom;
import static com.google.gwt.user.client.Widget.*;
import static java.lang.Inexistant.x;
class A {}",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].0, d[0].1), (3, Regle::MethodeAbsente));
        assert_eq!(d[0].2, "méthode absente du fork : java.lang.String.max");
    }

    #[test]
    fn REQ007_AC5_enum_values_et_value_of_implicites() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class A { void m() { Object a = Widget.Etat.values(); Object b = Widget.Etat.valueOf(\"x\"); Object c = Widget.Etat.zut(); } }",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].2, "méthode absente du fork : Widget.Etat.zut");
    }

    #[test]
    fn REQ009_AC1_parents_et_interfaces() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class A { void m() { Widget.alert(\"x\"); Widget.size(); Widget.formater(\"a\"); Widget.absente(); } }",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].2, "méthode absente du fork : Widget.absente");
    }

    #[test]
    fn REQ009_AC2_parent_inconnu_silencieux() {
        let d = verifier_texte(
            "class A { void m() { Outils.zut(); int b = Outils.C; int a = Outils.a(); } }",
            &[OUTILS],
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ009_AC3_arite() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class A { void m() { Widget.alert(\"a\", \"b\", \"c\"); Widget.alert(); Widget.alert(\"a\"); Widget.alert(/* m */ \"a\"); Widget.alert(\"a\" /* m */); } }",
            &[],
        );
        let msgs: Vec<_> = d.iter().map(|x| (x.1, x.2.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (
                    Regle::AriteMethode,
                    "aucune surcharge de Widget.alert ne prend 3 arguments"
                ),
                (
                    Regle::AriteMethode,
                    "aucune surcharge de Widget.alert ne prend 0 argument"
                ),
            ]
        );
    }

    #[test]
    fn REQ009_AC4_varargs_accepte_a_partir_de_params_moins_un() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class A { void m() { Widget.formater(\"a\"); Widget.formater(\"a\", 1, 2, 3); Widget.formater(); } }",
            &[],
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(
            d[0].2,
            "aucune surcharge de Widget.formater ne prend 0 argument"
        );
    }
}
