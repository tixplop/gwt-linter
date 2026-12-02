//! Lecture des `.gwt.xml` et détermination du code client.

use std::collections::{BTreeMap, HashSet, VecDeque};

/// Façon dont un fichier est du code client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Source,
    SuperSource,
}

/// Un élément `source` ou `super-source` avec ses filtres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regle {
    pub chemin: String,
    pub super_source: bool,
    pub includes: Vec<String>,
    pub excludes: Vec<String>,
    /// Position (ligne, colonne, à partir de 1) de l'élément ; `None` pour le `client` implicite.
    pub position: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// Dossier du `.gwt.xml` (relatif, séparateur `/`, sans `/` final).
    pub dossier: String,
    /// Paquet déduit du dossier, séparé par des points.
    pub paquet: String,
    pub inherits: Vec<String>,
    /// Position (ligne, colonne, à partir de 1) de chaque `inherits`, dans le même ordre.
    pub positions_inherits: Vec<(usize, usize)>,
    /// Nom du fichier sans `.gwt.xml`.
    pub nom_court: String,
    pub regles: Vec<Regle>,
    /// Les `<entry-point>` du module.
    pub entrees: Vec<Entree>,
}

/// Un élément `<entry-point>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub classe: String,
    /// Position (ligne, colonne, à partir de 1) de l'élément.
    pub position: (usize, usize),
}

impl Module {
    /// Le module déclare au moins un `<entry-point>`.
    pub fn entree(&self) -> bool {
        !self.entrees.is_empty()
    }

    /// Nom qualifié du module (`com.acme.App`).
    pub fn nom(&self) -> String {
        if self.paquet.is_empty() {
            self.nom_court.clone()
        } else {
            format!("{}.{}", self.paquet, self.nom_court)
        }
    }
}

fn liste(valeur: Option<&str>) -> Vec<String> {
    valeur
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Lit un `.gwt.xml` ; `paquets` : paquets déclarés par les fichiers Java de la même source.
pub fn lire_module(chemin: &str, texte: &str, paquets: &HashSet<String>) -> Result<Module, String> {
    let doc = roxmltree::Document::parse(texte).map_err(|e| format!("{chemin} : {e}"))?;
    let dossier = chemin.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let fichier = chemin.rsplit('/').next().unwrap_or(chemin);
    let mut module = Module {
        nom_court: fichier
            .strip_suffix(".gwt.xml")
            .unwrap_or(fichier)
            .to_string(),
        positions_inherits: Vec::new(),
        paquet: deduire_paquet(&dossier, paquets),
        dossier,
        inherits: Vec::new(),
        regles: Vec::new(),
        entrees: Vec::new(),
    };
    for n in doc.root_element().children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "inherits" => {
                if let Some(nom) = n.attribute("name") {
                    let pos = doc.text_pos_at(n.range().start);
                    module.inherits.push(nom.to_string());
                    module
                        .positions_inherits
                        .push((pos.row as usize, pos.col as usize));
                }
            }
            "entry-point" => {
                let pos = doc.text_pos_at(n.range().start);
                module.entrees.push(Entree {
                    classe: n.attribute("class").unwrap_or("").to_string(),
                    position: (pos.row as usize, pos.col as usize),
                });
            }
            nom @ ("source" | "super-source") => {
                let mut includes = liste(n.attribute("includes"));
                let mut excludes = liste(n.attribute("excludes"));
                for f in n.children().filter(|f| f.is_element()) {
                    let Some(nom_f) = f.attribute("name") else {
                        continue;
                    };
                    match f.tag_name().name() {
                        "include" => includes.push(nom_f.to_string()),
                        "exclude" => excludes.push(nom_f.to_string()),
                        _ => {}
                    }
                }
                let pos = doc.text_pos_at(n.range().start);
                module.regles.push(Regle {
                    position: Some((pos.row as usize, pos.col as usize)),
                    chemin: n
                        .attribute("path")
                        .unwrap_or("")
                        .trim_matches('/')
                        .to_string(),
                    super_source: nom == "super-source",
                    includes,
                    excludes,
                });
            }
            _ => {}
        }
    }
    if !module.regles.iter().any(|r| !r.super_source) {
        module.regles.push(Regle {
            chemin: "client".into(),
            super_source: false,
            includes: Vec::new(),
            excludes: Vec::new(),
            position: None,
        });
    }
    Ok(module)
}

/// Modules atteints depuis `depart` en suivant les `inherits` de `graphe` (nom → inherits) ;
/// un nom absent du graphe est sauté, un cycle ne boucle pas.
pub fn atteints(depart: &[String], graphe: &BTreeMap<String, Vec<String>>) -> HashSet<String> {
    let mut vus = HashSet::new();
    let mut a_voir: VecDeque<&String> = depart.iter().collect();
    while let Some(nom) = a_voir.pop_front() {
        if let Some(herites) = graphe.get(nom)
            && vus.insert(nom.clone())
        {
            a_voir.extend(herites);
        }
    }
    vus
}

/// Plus court chemin (largeur) de `arrivee` à `depart` dans le graphe des `inherits`, extrémités
/// comprises ; `None` si `depart` n'est pas atteint. Un `<inherits>` de `depart` vers `arrivee`
/// est sur un cycle si ce chemin existe.
pub fn cycle(
    depart: &str,
    arrivee: &str,
    graphe: &BTreeMap<String, Vec<String>>,
) -> Option<Vec<String>> {
    let mut parents: BTreeMap<&str, &str> = BTreeMap::new();
    let mut vus: HashSet<&str> = HashSet::from([arrivee]);
    let mut a_voir: VecDeque<&str> = VecDeque::from([arrivee]);
    while let Some(nom) = a_voir.pop_front() {
        if nom == depart {
            let mut chemin = vec![nom.to_string()];
            let mut courant = nom;
            while let Some(p) = parents.get(courant) {
                chemin.push(p.to_string());
                courant = p;
            }
            chemin.reverse();
            return Some(chemin);
        }
        for h in graphe.get(nom).into_iter().flatten() {
            if vus.insert(h) {
                parents.insert(h, nom);
                a_voir.push_back(h);
            }
        }
    }
    None
}

/// Plus longue fin du dossier qui est un paquet déclaré ou un début de paquet déclaré.
pub fn deduire_paquet(dossier: &str, paquets: &HashSet<String>) -> String {
    let segments: Vec<&str> = dossier.split('/').filter(|s| !s.is_empty()).collect();
    for debut in 0..segments.len() {
        let candidat = segments[debut..].join(".");
        let prefixe = format!("{candidat}.");
        if paquets
            .iter()
            .any(|p| *p == candidat || p.starts_with(&prefixe))
        {
            return candidat;
        }
    }
    segments.join(".")
}

/// Motif Ant (`*`, `**`, `?`) contre un chemin relatif.
pub fn motif_ant(motif: &str, chemin: &str) -> bool {
    let mut motif = motif.trim_start_matches('/').to_string();
    if motif.ends_with('/') {
        motif.push_str("**");
    }
    let m: Vec<&str> = motif.split('/').collect();
    let c: Vec<&str> = chemin.split('/').collect();
    segments(&m, &c)
}

fn segments(m: &[&str], c: &[&str]) -> bool {
    match m.split_first() {
        None => c.is_empty(),
        Some((&"**", reste)) => (0..=c.len()).any(|i| segments(reste, &c[i..])),
        Some((p, reste)) => {
            !c.is_empty() && glob(p.as_bytes(), c[0].as_bytes()) && segments(reste, &c[1..])
        }
    }
}

fn glob(p: &[u8], t: &[u8]) -> bool {
    match p.split_first() {
        None => t.is_empty(),
        Some((b'*', reste)) => (0..=t.len()).any(|i| glob(reste, &t[i..])),
        Some((b'?', reste)) => !t.is_empty() && glob(reste, &t[1..]),
        Some((x, reste)) => t.first() == Some(x) && glob(reste, &t[1..]),
    }
}

fn filtres_ok(regle: &Regle, relatif: &str) -> bool {
    (regle.includes.is_empty() || regle.includes.iter().any(|m| motif_ant(m, relatif)))
        && !regle.excludes.iter().any(|m| motif_ant(m, relatif))
}

/// Une seule règle `regle` du `module` couvre-t-elle le fichier `chemin` (relatif à la source),
/// qui déclare `paquet_declare`, filtres compris ?
/// Une `source` s'applique d'après le paquet déclaré ; une `super-source` d'après l'emplacement du fichier.
pub fn couvre(module: &Module, regle: &Regle, chemin: &str, paquet_declare: &str) -> bool {
    if regle.super_source {
        let racine = [module.dossier.as_str(), regle.chemin.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("/");
        return apres_racine(chemin, &racine).is_some_and(|relatif| filtres_ok(regle, relatif));
    }
    let nom = chemin.rsplit('/').next().unwrap_or(chemin);
    let racine = [module.paquet.as_str(), &regle.chemin.replace('/', ".")]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(".");
    let reste = if racine.is_empty() {
        Some(paquet_declare)
    } else if paquet_declare == racine {
        Some("")
    } else {
        paquet_declare.strip_prefix(&format!("{racine}."))
    };
    reste.is_some_and(|reste| {
        let relatif = if reste.is_empty() {
            nom.to_string()
        } else {
            format!("{}/{nom}", reste.replace('.', "/"))
        };
        filtres_ok(regle, &relatif)
    })
}

/// Le fichier `chemin`, qui déclare `paquet_declare`, est-il du code client ?
pub fn est_client(modules: &[Module], chemin: &str, paquet_declare: &str) -> Option<Client> {
    let mut resultat = None;
    for module in modules {
        for regle in &module.regles {
            if couvre(module, regle, chemin, paquet_declare) {
                if regle.super_source {
                    return Some(Client::SuperSource);
                }
                resultat = Some(Client::Source);
            }
        }
    }
    resultat
}

/// Chemin relatif à `racine` si `chemin` contient `racine/` à une frontière de segment.
fn apres_racine<'a>(chemin: &'a str, racine: &str) -> Option<&'a str> {
    if racine.is_empty() {
        return Some(chemin);
    }
    if let Some(r) = chemin.strip_prefix(&format!("{racine}/")) {
        return Some(r);
    }
    let milieu = format!("/{racine}/");
    chemin.find(&milieu).map(|i| &chemin[i + milieu.len()..])
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn module(xml: &str) -> Module {
        let paquets = HashSet::from(["com.acme.client".to_string()]);
        lire_module("com/acme/App.gwt.xml", xml, &paquets).unwrap()
    }

    #[test]
    fn REQ004_AC2_filtres_elements_et_attributs() {
        let m = module(
            r#"<module><source path="client">
                 <include name="**/*.java"/><exclude name="gen/**"/>
               </source>
               <source path="autre" includes="a/*.java, b/?.java" excludes="**/Skip*.java"/></module>"#,
        );
        let c = |p: &str, d: &str| est_client(std::slice::from_ref(&m), p, d);
        assert_eq!(
            c("com/acme/client/Vue.java", "com.acme.client"),
            Some(Client::Source)
        );
        assert_eq!(c("com/acme/client/gen/G.java", "com.acme.client.gen"), None);
        assert_eq!(
            c("com/acme/autre/a/X.java", "com.acme.autre.a"),
            Some(Client::Source)
        );
        assert_eq!(
            c("com/acme/autre/b/Y.java", "com.acme.autre.b"),
            Some(Client::Source)
        );
        assert_eq!(c("com/acme/autre/b/YY.java", "com.acme.autre.b"), None);
        assert_eq!(c("com/acme/autre/a/SkipMe.java", "com.acme.autre.a"), None);
        assert_eq!(c("com/acme/server/Dao.java", "com.acme.server"), None);
    }

    #[test]
    fn REQ004_AC2_motifs_ant() {
        assert!(motif_ant("**/*.java", "A.java"));
        assert!(motif_ant("**/*.java", "a/b/A.java"));
        assert!(motif_ant("a/**", "a/b/c.java"));
        assert!(motif_ant("a/", "a/b.java"));
        assert!(!motif_ant("a/*.java", "a/b/c.java"));
        assert!(motif_ant("?.java", "A.java"));
        assert!(!motif_ant("?.java", "AB.java"));
    }

    #[test]
    fn REQ004_AC3_defaut_client_sans_source() {
        let m = module(r#"<module><inherits name="com.google.gwt.user.User"/></module>"#);
        assert_eq!(m.inherits, ["com.google.gwt.user.User"]);
        assert_eq!(m.regles.len(), 1);
        assert_eq!(m.regles[0].chemin, "client");
        let c = |p: &str, d: &str| est_client(std::slice::from_ref(&m), p, d);
        assert_eq!(
            c("com/acme/client/Vue.java", "com.acme.client"),
            Some(Client::Source)
        );
        assert_eq!(c("com/acme/server/Dao.java", "com.acme.server"), None);
    }

    #[test]
    fn REQ021_AC1_AC2_AC3_couvre_une_regle_seule() {
        let m = module(
            r#"<module><source path="partage"/>
               <super-source path="trad"/>
               <source path="filtre" includes="a/*.java" excludes="**/Skip.java"/></module>"#,
        );
        assert_eq!(m.regles[0].position, Some((1, 9)));
        assert_eq!(m.regles[1].position, Some((2, 16)));
        let (src, sup, fil) = (&m.regles[0], &m.regles[1], &m.regles[2]);
        // AC1 : source d'après le paquet déclaré, sous-paquets compris.
        assert!(couvre(&m, src, "x/P.java", "com.acme.partage"));
        assert!(couvre(&m, src, "x/P.java", "com.acme.partage.sous"));
        assert!(!couvre(&m, src, "x/P.java", "com.acme.autre"));
        assert!(!couvre(&m, src, "x/P.java", "com.acme.partagexx"));
        // AC2 : super-source d'après l'emplacement.
        assert!(couvre(
            &m,
            sup,
            "com/acme/trad/java/lang/S.java",
            "java.lang"
        ));
        assert!(!couvre(&m, sup, "com/acme/autre/S.java", "java.lang"));
        // AC3 : filtres.
        assert!(couvre(&m, fil, "x/B.java", "com.acme.filtre.a"));
        assert!(!couvre(&m, fil, "x/B.java", "com.acme.filtre.b"));
        assert!(!couvre(&m, fil, "x/Skip.java", "com.acme.filtre.a"));
        // Le client implicite n'a pas de position.
        let implicite = module(r#"<module/>"#);
        assert_eq!(implicite.regles[0].position, None);
    }

    #[test]
    fn REQ020_AC1_entree_selon_entry_point() {
        let m = module(r#"<module><entry-point class="com.acme.client.App"/></module>"#);
        assert!(m.entree());
        assert_eq!(m.entrees[0].classe, "com.acme.client.App");
        assert_eq!(m.entrees[0].position, (1, 9));
        assert!(!module(r#"<module><inherits name="a.B"/></module>"#).entree());
    }

    fn graphe(liens: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        liens
            .iter()
            .map(|(n, h)| (n.to_string(), h.iter().map(|s| s.to_string()).collect()))
            .collect()
    }

    fn noms(s: HashSet<String>) -> Vec<String> {
        let mut v: Vec<_> = s.into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn REQ020_AC1_atteints_chaine_depart_multiples_et_absent_saute() {
        let g = graphe(&[
            ("A", &["B", "Absent"]),
            ("B", &["C"]),
            ("C", &[]),
            ("D", &["E"]),
            ("E", &[]),
            ("F", &[]),
        ]);
        let d = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(noms(atteints(&d(&["A"]), &g)), ["A", "B", "C"]);
        assert_eq!(
            noms(atteints(&d(&["A", "D"]), &g)),
            ["A", "B", "C", "D", "E"]
        );
        assert!(atteints(&d(&["Inconnu"]), &g).is_empty());
        assert!(atteints(&[], &g).is_empty());
    }

    #[test]
    fn REQ023_AC1_AC2_AC3_cycle_plus_court_chemin() {
        let g = graphe(&[
            ("A", &["B"]),
            ("B", &["C", "A"]),
            ("C", &["A"]),
            ("S", &["S"]),
            ("App", &["A"]),
        ]);
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // AC1 : arcs du cycle, plus court chemin (B → A, pas B → C → A).
        assert_eq!(cycle("A", "B", &g), Some(v(&["B", "A"])));
        assert_eq!(cycle("B", "A", &g), Some(v(&["A", "B"])));
        assert_eq!(cycle("B", "C", &g), Some(v(&["C", "A", "B"])));
        // AC2 : auto-héritage.
        assert_eq!(cycle("S", "S", &g), Some(v(&["S"])));
        // AC3 : un module qui mène au cycle sans en faire partie, et un inconnu.
        assert_eq!(cycle("App", "A", &g), None);
        assert_eq!(cycle("A", "Inconnu", &g), None);
    }

    #[test]
    fn REQ020_AC7_atteints_cycle() {
        let g = graphe(&[("A", &["B"]), ("B", &["A"])]);
        assert_eq!(noms(atteints(&["A".to_string()], &g)), ["A", "B"]);
    }

    #[test]
    fn super_source_et_paquet_deduit() {
        let m = lire_module(
            "src/main/resources/com/acme/App.gwt.xml",
            r#"<module><super-source path="translatable"/></module>"#,
            &HashSet::from(["com.acme.client".to_string()]),
        )
        .unwrap();
        assert_eq!(m.paquet, "com.acme");
        let ms = [m];
        assert_eq!(
            est_client(
                &ms,
                "src/main/resources/com/acme/translatable/java/lang/String.java",
                "java.lang"
            ),
            Some(Client::SuperSource)
        );
        assert_eq!(
            est_client(
                &ms,
                "src/main/java/com/acme/client/V.java",
                "com.acme.client"
            ),
            Some(Client::Source)
        );
    }
}
