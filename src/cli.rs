use clap::error::{ContextKind, ContextValue, ErrorKind};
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
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => match e.kind() {
            ErrorKind::DisplayHelp
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            | ErrorKind::DisplayVersion => e.exit(),
            _ => {
                eprintln!("erreur : {}", message_usage(&e));
                eprintln!("Pour plus d'informations, lancez « gwt-fork-linter --help ».");
                std::process::exit(2);
            }
        },
    };
    if !cli.project.is_dir() {
        eprintln!(
            "erreur : le projet est introuvable : {}",
            cli.project.display()
        );
        std::process::exit(2);
    }
    cli
}

fn contexte(e: &clap::Error, kind: ContextKind) -> Option<String> {
    match e.get(kind)? {
        ContextValue::String(s) => Some(s.clone()),
        ContextValue::Strings(v) => Some(v.join(", ")),
        _ => None,
    }
}

/// Message d'erreur d'usage en français, construit depuis le type d'erreur de clap.
fn message_usage(e: &clap::Error) -> String {
    let arg = contexte(e, ContextKind::InvalidArg);
    let nom = |a: &Option<String>| {
        a.as_deref()
            .and_then(|a| a.split_whitespace().next())
            .map(|a| format!("« {a} »"))
    };
    let valeur = contexte(e, ContextKind::InvalidValue).filter(|v| !v.is_empty());
    match (e.kind(), nom(&arg)) {
        (ErrorKind::UnknownArgument, Some(a)) => format!("option inconnue : {a}"),
        (ErrorKind::MissingRequiredArgument, _) => {
            let liste = contexte(e, ContextKind::InvalidArg).unwrap_or_default();
            let liste = liste
                .split(", ")
                .map(|a| format!("« {} »", a.split_whitespace().next().unwrap_or(a)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("l'option obligatoire {liste} est absente")
        }
        (ErrorKind::InvalidValue | ErrorKind::ValueValidation, Some(a)) => match valeur {
            Some(v) => {
                let valides = contexte(e, ContextKind::ValidValue)
                    .map(|l| format!(" (valeurs possibles : {l})"))
                    .unwrap_or_default();
                format!("valeur invalide « {v} » pour l'option {a}{valides}")
            }
            None => format!("l'option {a} attend une valeur"),
        },
        (ErrorKind::TooManyValues, Some(a)) => format!("trop de valeurs pour {a}"),
        (ErrorKind::ArgumentConflict, Some(a)) => {
            format!("l'option {a} est en conflit avec une autre")
        }
        (_, Some(a)) => format!("ligne de commande invalide : {a}"),
        (_, None) => "ligne de commande invalide".to_string(),
    }
}
