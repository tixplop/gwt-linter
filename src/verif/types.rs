//! Règles `type-indisponible`, `type-non-client` et `dependance-non-client`.

use super::portee::{Portee, Resolution};
use super::{est_type, parcourir, texte};
use crate::declarations::qualifier;
use crate::index::Type;
use crate::projet::ContexteFichier;
use crate::rapport::{Diagnostic, Regle};
use std::collections::HashSet;
use tree_sitter::Node;

struct Etat<'c, 'a> {
    ctx: &'c ContexteFichier<'a>,
    diagnostics: Vec<Diagnostic>,
    /// Premiers segments des noms vérifiés hors parties sautées.
    utilises: HashSet<String>,
    /// Types déclarés dans le fichier, calculés à la première référence suivie.
    fichier: Option<Fichier>,
}

/// Types déclarés dans le fichier.
#[derive(Default)]
struct Fichier {
    /// Types de premier niveau : octet de début et de fin, nom qualifié.
    niveaux: Vec<(usize, usize, String)>,
    /// Noms qualifiés de tous les types déclarés, imbriqués compris.
    declares: HashSet<String>,
}

fn nom_du_type(n: Node, src: &str) -> String {
    n.child_by_field_name("name")
        .map_or(String::new(), |c| texte(c, src).to_string())
}

fn declares(n: Node, src: &str, q: &str, sortie: &mut HashSet<String>) {
    sortie.insert(q.to_string());
    for c in n.named_children(&mut n.walk()) {
        if est_type(c.kind()) {
            declares(c, src, &qualifier(q, &nom_du_type(c, src)), sortie);
        } else {
            declares(c, src, q, sortie);
        }
    }
}

impl Etat<'_, '_> {
    fn signaler(&mut self, octet: usize, regle: Regle, message: String) {
        self.diagnostics
            .push(self.ctx.diagnostic(octet, regle, message));
    }

    /// Vérifie un nom de type écrit à l'octet `debut`.
    fn nom(&mut self, p: &Portee, ecrit: &str, debut: usize) {
        let tete = ecrit.split('.').next().unwrap_or("");
        self.utilises.insert(tete.to_string());
        // Un import fautif est signalé une fois, à l'import ; ses utilisations seules ne le sont pas.
        if let Some(q) = p.imports.get(tete) {
            let seul = !ecrit.contains('.');
            if seul
                || !matches!(
                    p.qualifie(&q.split('.').collect::<Vec<_>>()),
                    Resolution::Type(_)
                )
            {
                return;
            }
        }
        match p.resoudre(ecrit) {
            Resolution::Absent => self.signaler(
                debut,
                Regle::TypeIndisponible,
                format!("type indisponible côté client : {ecrit}"),
            ),
            Resolution::Type(t) => self.type_trouve(t, debut, &p.paquet),
            _ => {}
        }
    }

    /// Type connu référencé à l'octet `debut` : `type-non-client` hors chemin client, sinon
    /// `dependance-non-client` si une chaîne de types du projet ou d'une bibliothèque y mène.
    fn type_trouve(&mut self, t: &Type, debut: usize, paquet: &str) {
        if !t.client {
            self.signaler(
                debut,
                Regle::TypeNonClient,
                format!("type non client : {}", t.nom),
            );
            return;
        }
        let Some(dep) = self.ctx.dependances else {
            return;
        };
        let fichier = self.fichier.get_or_insert_with(|| {
            let mut f = Fichier::default();
            let racine = self.ctx.arbre.root_node();
            for n in racine.named_children(&mut racine.walk()) {
                if est_type(n.kind()) {
                    let q = qualifier(paquet, &nom_du_type(n, self.ctx.texte));
                    f.niveaux.push((n.start_byte(), n.end_byte(), q.clone()));
                    declares(n, self.ctx.texte, &q, &mut f.declares);
                }
            }
            f
        });
        if fichier.declares.contains(&t.nom) {
            return;
        }
        if let Some(chaine) = dep.chaine(&t.nom) {
            // Type de premier niveau qui contient la référence ; un import : le premier du fichier.
            let racine = fichier
                .niveaux
                .iter()
                .find(|(d, f, _)| (*d..*f).contains(&debut))
                .or(fichier.niveaux.first())
                .map_or("", |n| n.2.as_str());
            let message = format!("dépendance non client : {racine} → {}", chaine.join(" → "));
            self.signaler(debut, Regle::DependanceNonClient, message);
        }
    }

    /// Qualificatif d'un appel ou d'un accès : `Method.invoke()`, `java.util.Map.Entry.X`.
    fn qualificatif(&mut self, p: &Portee, objet: Node) {
        let Some(segments) = aplatir(objet, self.ctx.texte) else {
            return;
        };
        let tete = segments[0];
        if p.variables.contains(tete) || p.champ_herite(tete) {
            return;
        }
        let Some(i) = segments
            .iter()
            .position(|s| s.chars().next().is_some_and(char::is_uppercase))
        else {
            return;
        };
        if i > 0 && p.ancetres_incertains() {
            return;
        }
        self.nom(p, &segments[..=i].join("."), objet.start_byte());
    }
}

/// Segments d'une chaîne d'identifiants `a.b.C` ; `None` si ce n'est pas qu'une telle chaîne.
pub(super) fn aplatir<'t>(n: Node, src: &'t str) -> Option<Vec<&'t str>> {
    match n.kind() {
        "identifier" => Some(vec![n.utf8_text(src.as_bytes()).ok()?]),
        "field_access" => {
            let mut s = aplatir(n.child_by_field_name("object")?, src)?;
            s.push(
                n.child_by_field_name("field")?
                    .utf8_text(src.as_bytes())
                    .ok()?,
            );
            Some(s)
        }
        _ => None,
    }
}

fn objet_de_chaine(n: Node) -> bool {
    n.parent().is_some_and(|p| {
        matches!(p.kind(), "field_access" | "method_invocation")
            && p.child_by_field_name("object") == Some(n)
    })
}

pub fn verifier(ctx: &ContexteFichier) -> Vec<Diagnostic> {
    let mut etat = Etat {
        ctx,
        diagnostics: Vec::new(),
        utilises: HashSet::new(),
        fichier: None,
    };
    let fin = parcourir(ctx, &mut |n, p| match n.kind() {
        "type_identifier" | "scoped_type_identifier" => {
            if n.parent()
                .is_some_and(|x| x.kind() == "scoped_type_identifier")
            {
                return;
            }
            let ecrit: String = n
                .utf8_text(ctx.texte.as_bytes())
                .unwrap_or("")
                .split_whitespace()
                .collect();
            if !ecrit.contains(['<', '@']) {
                etat.nom(p, &ecrit, n.start_byte());
            }
        }
        "method_invocation" | "field_access" => {
            if n.kind() == "field_access" && objet_de_chaine(n) {
                return;
            }
            if let Some(objet) = n.child_by_field_name("object") {
                etat.qualificatif(p, objet);
            }
        }
        _ => {}
    });
    let utilises = std::mem::take(&mut etat.utilises);
    for (debut, q) in &fin.portee.imports_simples {
        let simple = q.rsplit('.').next().unwrap_or("");
        if fin.ignores.contains(simple) && !utilises.contains(simple) {
            continue;
        }
        match fin.portee.qualifie(&q.split('.').collect::<Vec<_>>()) {
            Resolution::Absent => etat.signaler(
                *debut,
                Regle::TypeIndisponible,
                format!("type indisponible côté client : {q}"),
            ),
            Resolution::Type(t) => etat.type_trouve(t, *debut, &fin.portee.paquet),
            _ => {}
        }
    }
    etat.diagnostics
}

#[cfg(test)]
#[allow(non_snake_case)]
pub(super) mod tests {
    use super::*;
    use crate::index::{Index, Origine};
    use crate::sources::{self, Contenu, Fichier};
    use std::path::PathBuf;
    use tree_sitter::Parser;

    pub(in crate::verif) fn mini() -> Index {
        let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
        Index::construire(&sources::lire(&dossier).unwrap(), Origine::Fork).unwrap()
    }

    /// Vérifie `texte` (paquet `com.acme.client`) avec le mini fork et les types du fichier.
    pub(in crate::verif) fn verifier_dans(
        verification: crate::projet::Verification,
        mut index: Index,
        texte: &str,
    ) -> Vec<(usize, usize, Regle, String)> {
        let contenu = Contenu {
            fichiers: vec![
                Fichier {
                    chemin: "com/acme/App.gwt.xml".into(),
                    texte: "<module/>".into(),
                },
                Fichier {
                    chemin: "com/acme/client/A.java".into(),
                    texte: texte.into(),
                },
            ],
            illisibles: vec![],
        };
        let projet = Index::construire_complet(&contenu, Origine::Projet, &index).unwrap();
        index.fusionner(projet.index);
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_java::LANGUAGE.into())
            .unwrap();
        let arbre = parser.parse(texte, None).unwrap();
        let dependances = crate::dependances::Dependances::calculer(&index);
        let ctx = ContexteFichier {
            chemin: "A.java",
            texte,
            arbre: &arbre,
            index: &index,
            niveau_java: None,
            dependances: Some(&dependances),
        };
        let mut sortie: Vec<_> = verification(&ctx)
            .into_iter()
            .map(|d| (d.ligne, d.colonne, d.regle, d.message))
            .collect();
        sortie.sort();
        sortie
    }

    fn verifier_texte(texte: &str) -> Vec<(usize, usize, Regle, String)> {
        verifier_dans(
            verifier,
            mini(),
            &format!("package com.acme.client;\n{texte}"),
        )
    }

    fn lignes(d: &[(usize, usize, Regle, String)]) -> Vec<usize> {
        d.iter().map(|x| x.0).collect()
    }

    #[test]
    fn REQ005_AC1_import_simple_signale_une_fois() {
        let d = verifier_texte("import java.lang.reflect.Method;\nclass A { Method m; }");
        assert_eq!(lignes(&d), [2], "{d:?}");
        assert_eq!(d[0].2, Regle::TypeIndisponible);
        assert_eq!(
            d[0].3,
            "type indisponible côté client : java.lang.reflect.Method"
        );
    }

    #[test]
    fn REQ005_AC1_positions_sans_import() {
        let d = verifier_texte(
            "class B extends Method {}
class C implements Method {}
class A {
  Method champ;
  Method retour(Method param) throws Method {
    Method local = null;
    Object o = new Method();
    Method.invoke();
    java.lang.reflect.Method.invoke();
    java.util.List<Method> l = null;
    try { } catch (Method e) { }
    Object c = (Method) o;
    boolean b = o instanceof Method;
    return null;
  }
}",
        );
        assert!(d.iter().all(|x| x.2 == Regle::TypeIndisponible), "{d:?}");
        let mut l = lignes(&d);
        l.sort();
        // retour (5), paramètre (5), throws (5) : trois erreurs sur la même ligne.
        assert_eq!(l, [2, 3, 5, 6, 6, 6, 7, 8, 9, 10, 11, 12, 13, 14], "{d:?}");
        assert!(
            d.iter()
                .any(|x| x.0 == 10 && x.3.ends_with(": java.lang.reflect.Method"))
        );
    }

    #[test]
    fn REQ005_AC2_types_imbriques_et_herites() {
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
import com.google.gwt.user.client.Widget.Etat;
class Base { static class In {} }
class Der extends Base { In x; Base.In y; }
class A {
  Widget.Etat a;
  com.google.gwt.user.client.Widget.Interne b;
  Etat c;
  Widget.Absent d;
}
class V2 { Object p = new Inexistant() { Zut z; }; }",
        );
        assert_eq!(lignes(&d), [10, 12], "{d:?}");
        assert_eq!(d[0].3, "type indisponible côté client : Widget.Absent");
        assert_eq!(d[1].3, "type indisponible côté client : Inexistant");
        // Classe anonyme : types imbriqués hérités du type créé, même générique, sans import de l'imbriqué.
        let d = verifier_texte(
            "import com.google.gwt.user.client.Widget;
class V2 { Object o = new Widget() { Etat e; }; Object p = new Widget<String>() { Etat e; }; }",
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ005_AC3_ordre_de_resolution_et_nom_tel_qu_ecrit() {
        let d = verifier_texte(
            "import java.util.List;
class Autre {}
class A {
  List a;
  Autre b;
  String c;
  A d;
  Inconnu e;
  Inconnu.Interne f;
}",
        );
        assert_eq!(lignes(&d), [9, 10], "{d:?}");
        assert_eq!(d[0].3, "type indisponible côté client : Inconnu");
        assert_eq!(d[1].3, "type indisponible côté client : Inconnu.Interne");
        // Un type imbriqué l'emporte sur un type du même nom venu d'un import `*` (hors client).
        let d = verifier_texte(
            "import com.google.gwt.dev.*;
class A { class Compiler {} Compiler a; }
class B { Compiler b; }",
        );
        assert_eq!(lignes(&d), [4], "{d:?}");
        // Le paquet courant l'emporte aussi sur l'import `*`.
        let d = verifier_texte(
            "import com.google.gwt.dev.*;
class Compiler {}
class B { Compiler b; }",
        );
        assert!(d.is_empty(), "{d:?}");
        // Un parent inconnu peut expliquer le nom.
        let d = verifier_texte("class A extends Inconnu { Autre a; }");
        assert_eq!(lignes(&d), [2], "{d:?}");
    }

    #[test]
    fn REQ005_AC4_import_joker_et_import_simple() {
        let d = verifier_texte(
            "import com.autre.*;
class A { Inconnu a; Inconnu.Interne b; }",
        );
        assert!(d.is_empty(), "{d:?}");
        // Un import simple fixe le nom : le joker n'explique plus rien pour ce nom.
        let d = verifier_texte(
            "import com.autre.*;
import java.util.List;
class A { List a; }",
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ005_AC5_fichier_ligne_colonne() {
        let d =
            verifier_texte("class A {\n    java.lang.reflect.Method m;\n    int x = Method.F;\n}");
        assert_eq!((d[0].0, d[0].1), (3, 5), "{d:?}");
        assert_eq!((d[1].0, d[1].1), (4, 13), "{d:?}");
    }

    #[test]
    fn REQ006_AC2_type_hors_chemin_client_du_fork_ou_d_une_bibliotheque() {
        let d = verifier_texte(
            "import com.google.gwt.dev.Compiler;
class A { com.google.gwt.dev.Compiler c; }",
        );
        assert_eq!(lignes(&d), [2, 3], "{d:?}");
        assert!(d.iter().all(|x| x.2 == Regle::TypeNonClient));
        assert_eq!(d[0].3, "type non client : com.google.gwt.dev.Compiler");
        // Même règle pour un type de bibliothèque hors de ses chemins client.
        let mut index = mini();
        let mut t = index
            .chercher("com.google.gwt.dev.Compiler")
            .unwrap()
            .clone();
        t.origine = Origine::Bibliotheque;
        t.nom = "com.lib.Serveur".into();
        index.types.insert(t.nom.clone(), t);
        let d = verifier_dans(
            verifier,
            index,
            "package com.acme.client;\nclass A { com.lib.Serveur s; }",
        );
        assert_eq!(d[0].2, Regle::TypeNonClient);
        assert_eq!(d[0].3, "type non client : com.lib.Serveur");
    }

    #[test]
    fn REQ010_AC1_commentaires_et_chaines() {
        let d = verifier_texte(
            "/** Method */
class A {
  // Method
  /* Method */
  String s = \"Method\" + \"java.lang.reflect.Method\";
  native void f() /*-{ Method }-*/;
}",
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ010_AC2_parametres_de_type() {
        let d = verifier_texte(
            "class A<T extends Comparable<T>> {
  T champ;
  <U extends Runnable> U f(T t, U u) { T x = t; U.class.getName(); return u; }
  static class B<V> { V v; }
}",
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ010_AC3_gwt_incompatible() {
        let d = verifier_texte(
            "@GwtIncompatible class B { Method m; }
class A {
  @com.google.gwt.core.shared.GwtIncompatible(\"x\") Method champ;
  @GwtIncompatible Method f() { Method.x(); return null; }
  @other.GwtIncompatible A(Method m) { }
  Method seul;
}",
        );
        assert_eq!(lignes(&d), [7], "{d:?}");
    }

    #[test]
    fn REQ010_AC4_import_utilise_seulement_sous_gwt_incompatible() {
        let d = verifier_texte(
            "import java.lang.reflect.Method;
import java.lang.reflect.Field;
import javax.annotation.Nullable;
class A {
  @GwtIncompatible Method f() { return null; }
  @GwtIncompatible Field g;
  @Nullable String s;
}",
        );
        assert!(d.is_empty(), "{d:?}");
        // Utilisé aussi hors partie incompatible : signalé.
        let d = verifier_texte(
            "import java.lang.reflect.Method;
class A { @GwtIncompatible Method f() { return null; } Method g; }",
        );
        assert_eq!(lignes(&d), [2], "{d:?}");
    }

    /// Mini fork plus un projet : `com.acme.client.B` (client) utilise `com.acme.server.Dao`
    /// (hors chemin client) .
    fn avec_projet() -> Index {
        let contenu = Contenu {
            fichiers: vec![
                Fichier {
                    chemin: "com/acme/App.gwt.xml".into(),
                    texte: "<module><source path=\"client\"/></module>".into(),
                },
                Fichier {
                    chemin: "com/acme/client/B.java".into(),
                    texte: "package com.acme.client;
public class B { com.acme.server.Dao d; }"
                        .into(),
                },
                Fichier {
                    chemin: "com/acme/server/Dao.java".into(),
                    texte: "package com.acme.server;\npublic class Dao {}".into(),
                },
            ],
            illisibles: vec![],
        };
        let mut index = mini();
        let projet = Index::construire_complet(&contenu, Origine::Projet, &index).unwrap();
        index.fusionner(projet.index);
        index
    }

    const CHAINE: &str =
        "dépendance non client : com.acme.client.A → com.acme.client.B → com.acme.server.Dao";

    #[test]
    fn REQ025_AC1_AC7_une_erreur_par_reference_aux_positions_de_type_non_client() {
        // Type importé : signalé une fois, à l'import.
        let d = verifier_dans(
            verifier,
            avec_projet(),
            "package com.acme.client;\nimport com.acme.client.B;\nclass A { B x; B y; }",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].0, d[0].1, d[0].2), (2, 8, Regle::DependanceNonClient));
        assert_eq!(d[0].3, CHAINE);
        // Sans import : à chaque utilisation (type, `new`, qualificatif statique).
        let d = verifier_dans(
            verifier,
            avec_projet(),
            "package com.acme.client;\nclass A {\n  B x;\n  Object o = new B();\n  void f() { B.g(); }\n}",
        );
        let l: Vec<_> = d.iter().map(|x| (x.0, x.2)).collect();
        assert_eq!(
            l,
            [
                (3, Regle::DependanceNonClient),
                (4, Regle::DependanceNonClient),
                (5, Regle::DependanceNonClient)
            ],
            "{d:?}"
        );
        assert!(d.iter().all(|x| x.3 == CHAINE));
    }

    #[test]
    fn REQ025_AC6_pas_de_doublon_avec_type_non_client() {
        let d = verifier_dans(
            verifier,
            avec_projet(),
            "package com.acme.client;\nclass A { com.acme.server.Dao d; }",
        );
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].2, Regle::TypeNonClient);
    }

    #[test]
    fn REQ025_AC6_un_type_du_fork_ne_donne_jamais_dependance_non_client() {
        // `Widget` est un type client du fork ; même s'il référençait un type non client.
        let mut index = avec_projet();
        index
            .types
            .get_mut("com.google.gwt.user.client.Widget")
            .unwrap()
            .references = vec!["com.acme.server.Dao".into()];
        let d = verifier_dans(
            verifier,
            index,
            "package com.acme.client;\nimport com.google.gwt.user.client.Widget;\nclass A { Widget w; }",
        );
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn REQ025_AC6_les_types_du_fichier_lui_meme_ne_sont_pas_signales() {
        let d = verifier_dans(
            verifier,
            avec_projet(),
            "package com.acme.client;\nclass A {\n  static A instance;\n  B b;\n  Inner i;\n  static class Inner { A a; Inner2 j; }\n  static class Inner2 {}\n}\nclass Autre { A a; Autre z; A.Inner i; }",
        );
        let l: Vec<_> = d.iter().map(|x| (x.0, x.2)).collect();
        assert_eq!(l, [(4, Regle::DependanceNonClient)], "{d:?}");
    }

    #[test]
    fn REQ025_AC7_le_premier_nom_est_le_type_de_premier_niveau_de_la_reference() {
        let d = verifier_dans(
            verifier,
            avec_projet(),
            "package com.acme.client;\nimport com.acme.client.B;\nclass A {}\nclass Second { Object o = new com.acme.client.B(); }",
        );
        assert_eq!(d.len(), 2, "{d:?}");
        // Import : premier type du fichier ; utilisation : type qui la contient.
        assert_eq!(d[0].3, CHAINE);
        assert!(
            d[1].3
                .starts_with("dépendance non client : com.acme.client.Second → "),
            "{d:?}"
        );
    }
}
