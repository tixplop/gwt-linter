mod cli;

use gwt_fork_linter::cache;
use gwt_fork_linter::index::{Index, Origine};
use gwt_fork_linter::niveau;
use gwt_fork_linter::projet;
use std::path::Path;

fn index_ou_sortie(source: &Path, origine: Origine, nom: &str, cli: &cli::Cli) -> Index {
    let dossier = cache::dossier_cache_env(cli.cache_dir.clone());
    cache::charger(source, origine, &dossier, cli.verbose).unwrap_or_else(|e| {
        eprintln!("erreur : {nom} : {e}");
        std::process::exit(2);
    })
}

fn main() {
    let cli = cli::parse_args();
    let mut index = index_ou_sortie(&cli.fork, Origine::Fork, "fork", &cli);
    let niveau_java = cli.gwt_version.or_else(|| niveau::depuis_fork(&index));
    if cli.verbose {
        match niveau_java {
            Some(n) => eprintln!("niveau Java du fork : {n}"),
            None => {
                eprintln!("niveau Java du fork inconnu : fonctions du langage non vérifiées")
            }
        }
    }
    for lib in &cli.lib {
        index.fusionner(index_ou_sortie(lib, Origine::Bibliotheque, "lib", &cli));
    }
    let verif_libs = cli.verifier_libs.then_some(projet::VerifLibs {
        libs: &cli.lib,
        strictes: cli.libs_strictes,
    });
    let rapport = projet::analyser(
        &cli.project,
        index,
        &cli.files,
        niveau_java,
        &cli.module,
        verif_libs,
    )
    .unwrap_or_else(|e| {
        eprintln!("erreur : {e}");
        std::process::exit(2);
    });
    let sortie = match cli.format {
        cli::Format::Text => rapport.texte(),
        cli::Format::Json => rapport.json(),
    };
    print!("{sortie}");
    std::process::exit(rapport.code_retour());
}
