use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
}

/// Vérifie le code client GWT d'un projet contre le fork GWT.
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// Dossier ou jar de sources du fork GWT
    #[arg(long)]
    pub fork: PathBuf,
    /// Source de référence supplémentaire (répétable)
    #[arg(long)]
    pub lib: Vec<PathBuf>,
    /// Dossier du projet (défaut : dossier courant)
    #[arg(long, default_value = ".")]
    pub project: PathBuf,
    /// Format du rapport
    #[arg(long, value_enum, default_value = "text")]
    pub format: Format,
    /// Dossier du cache de l'index
    #[arg(long)]
    pub cache_dir: Option<PathBuf>,
    /// Affiche des détails sur la progression
    #[arg(long)]
    pub verbose: bool,
    /// Fichiers à vérifier (défaut : tout le code client)
    pub files: Vec<PathBuf>,
}

/// Erreur d'usage ou projet absent : message sur stderr, code 2.
pub fn parse_args() -> Cli {
    let cli = Cli::parse();
    if !cli.project.is_dir() {
        eprintln!(
            "erreur : le projet est introuvable : {}",
            cli.project.display()
        );
        std::process::exit(2);
    }
    cli
}
