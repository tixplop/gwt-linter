//! Niveau Java accepté par le fork (REQ-019, DEC-004).

use crate::index::Index;

/// Niveau Java d'une version de GWT (`2.8.2`, `2.12.0-acme`…).
pub fn depuis_version_gwt(version: &str) -> Result<u32, String> {
    let illisible = || format!("version de GWT illisible : « {version} » (attendu : 2.8.2)");
    let mut parties = version.trim().splitn(3, '.');
    let nombre = |p: Option<&str>| -> Option<u32> {
        let p = p?;
        let fin = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
        p[..fin].parse().ok()
    };
    let majeur = nombre(parties.next()).ok_or_else(illisible)?;
    if majeur > 2 {
        return Ok(17);
    }
    let mineur = nombre(parties.next()).ok_or_else(illisible)?;
    match (majeur, mineur) {
        (2, 8) => Ok(8),
        (2, 9..=11) => Ok(11),
        (2, 12..) => Ok(17),
        _ => Err(format!(
            "version de GWT trop ancienne : « {version} » (2.8 minimum)"
        )),
    }
}

/// Plus grand `n` des constantes `JAVA<n>` de l'enum `SourceLevel` du fork, s'il y est.
pub fn depuis_fork(index: &Index) -> Option<u32> {
    index
        .chercher("com.google.gwt.dev.util.arg.SourceLevel")?
        .champs
        .iter()
        .filter_map(|c| c.nom.strip_prefix("JAVA")?.parse::<u32>().ok())
        .max()
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use crate::index::{Champ, Genre, Origine, Type};

    #[test]
    fn REQ019_AC1_table_des_versions() {
        for (v, n) in [
            ("2.8.0", 8),
            ("2.8.2-acme", 8),
            ("2.9.0", 11),
            ("2.10.0", 11),
            ("2.11.1", 11),
            ("2.12.0", 17),
            ("2.13", 17),
            ("3.0.0", 17),
        ] {
            assert_eq!(depuis_version_gwt(v), Ok(n), "{v}");
        }
    }

    #[test]
    fn REQ019_AC2_version_illisible_ou_trop_ancienne() {
        for v in ["abc", "", "2", "2.x", "2.7.0", "1.9", "2.7.9"] {
            assert!(depuis_version_gwt(v).is_err(), "{v}");
        }
    }

    fn avec_source_level(constantes: &[&str]) -> Index {
        let nom = "com.google.gwt.dev.util.arg.SourceLevel";
        let mut index = Index::default();
        index.types.insert(
            nom.into(),
            Type {
                nom: nom.into(),
                genre: Genre::Enum,
                parent: None,
                interfaces: vec![],
                parametres_type: vec![],
                methodes: vec![],
                constructeurs: vec![],
                champs: constantes
                    .iter()
                    .map(|c| Champ {
                        nom: c.to_string(),
                        type_champ: nom.into(),
                        variable: false,
                    })
                    .collect(),
                imbriques: vec![],
                client: false,
                modules_client: Vec::new(),
                origine: Origine::Fork,
                references: Vec::new(),
            },
        );
        index
    }

    #[test]
    fn REQ019_AC3_plus_grande_constante_du_fork() {
        let index = avec_source_level(&["JAVA8", "JAVA11", "JAVA9", "AUTRE"]);
        assert_eq!(depuis_fork(&index), Some(11));
        assert_eq!(depuis_fork(&Index::default()), None);
        assert_eq!(depuis_fork(&avec_source_level(&["AUTRE"])), None);
    }
}
