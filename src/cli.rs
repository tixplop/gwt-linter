use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgAction, Parser, ValueEnum};
use gwt_fork_linter::niveau;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
}

/// Aide affichée par `--help` : texte fixe en français.
const AIDE: &str = "\
Vérifie le code client GWT d'un projet contre le fork GWT : types, méthodes, champs et références JSNI absents du fork.

Utilisation : gwt-fork-linter --fork <chemin> [--lib <chemin>]… [--project <dossier>] [--gwt-version <version>] [--module <nom>]… [--verifier-libs] [--libs-strictes] [--format text|json] [--cache-dir <dossier>] [--verbose] [fichiers…]

Options :
  --fork <chemin>          Dossier ou jar de sources du fork GWT (obligatoire)
  --lib <chemin>           Source de référence supplémentaire, dossier ou jar (répétable)
  --project <dossier>      Dossier du projet à vérifier (défaut : `.`, le dossier courant)
  --gwt-version <version>  Version de GWT du fork, d'où le niveau Java accepté, par exemple `2.8.2` (sans défaut : détecté dans le fork par `SourceLevel` si possible)
  --module <nom>           Module de départ à la place de ceux qui déclarent un `<entry-point>` (répétable, sans défaut)
  --verifier-libs          Vérifie aussi le code client des `--lib` atteint depuis les modules d'entrée (diagnostics en avertissement ; sans effet si des fichiers sont donnés)
  --libs-strictes          Avec `--verifier-libs`, les diagnostics des bibliothèques sont des erreurs au lieu d'avertissements (sans effet seul)
  --format <format>        Format du rapport : `text` (défaut) ou `json`
  --cache-dir <dossier>    Dossier du cache de l'index (défaut : `$XDG_CACHE_HOME/gwt-fork-linter/`, sinon `~/.cache/gwt-fork-linter/`)
  --verbose                Affiche des détails sur la progression
  -h, --help               Affiche cette aide
  -V, --version            Affiche la version

Arguments :
  fichiers…                Fichiers à vérifier ; sans fichiers, tout le code client du projet (les autres fichiers, non client ou non `.java`, sont ignorés)

Exemples :
  Tout le projet courant :
    gwt-fork-linter --fork ~/gwt-fork/src
  Fichiers ciblés, comme dans un pre-commit :
    gwt-fork-linter --fork ~/gwt-fork/src src/com/acme/client/App.java
  Rapport JSON avec une bibliothèque de plus :
    gwt-fork-linter --fork ~/gwt-fork/src --lib libs/extra-sources.jar --format json

Rapport :
  Une ligne par problème : <fichier>:<ligne>:<colonne>: <niveau> [<règle>] <message>
  Avec --format json : un objet {\"diagnostics\":[…],\"erreurs\":n,\"avertissements\":n}.

Codes retour :
  0 : aucune erreur (les avertissements sont permis)
  1 : au moins une erreur
  2 : usage incorrect, projet, fork ou --lib introuvable ou illisible

Règles :
  Erreurs :
    syntaxe-invalide         erreur de syntaxe (la première de chaque fichier)
    type-indisponible        type absent du fork et des --lib
    type-non-client          type connu mais hors des chemins client des modules GWT
    dependance-non-client    type client dont un type référencé, de proche en proche, est hors des chemins client
    methode-absente          méthode absente du type
    champ-absent             champ absent du type
    arite-methode            aucune méthode du type n'accepte ce nombre d'arguments
    jsni-type-introuvable    type introuvable dans une référence JSNI
    jsni-membre-absent       membre absent dans une référence JSNI
    jsni-signature-invalide  signature invalide dans une référence JSNI
    jsni-arite               nombre d'arguments incorrect dans une référence JSNI
    langage-non-supporte     fonction du langage Java que la version de GWT du fork n'accepte pas
  Avertissements (ne changent pas le code retour) :
    module-introuvable       module hérité absent
    fichier-non-analysable   fichier non UTF-8
    aucun-module-entree      aucun <entry-point> : tous les modules comptent comme code client
    source-vide              chemin client (source, super-source) sans aucun fichier Java
    entry-point-introuvable  classe d'un <entry-point> introuvable dans le projet
    heritage-cyclique        modules qui s'héritent en cercle
";

/// Vérifie le code client GWT d'un projet contre le fork GWT.
#[derive(Parser, Debug)]
#[command(version, disable_help_flag = true, override_help = AIDE)]
pub struct Cli {
    /// Affiche cette aide
    #[arg(short = 'h', long, action = ArgAction::Help)]
    help: Option<bool>,
    /// Dossier ou jar de sources du fork GWT
    #[arg(long)]
    pub fork: PathBuf,
    /// Source de référence supplémentaire (répétable)
    #[arg(long)]
    pub lib: Vec<PathBuf>,
    /// Dossier du projet (défaut : dossier courant)
    #[arg(long, default_value = ".")]
    pub project: PathBuf,
    /// Version de GWT du fork (niveau Java accepté)
    #[arg(long, value_parser = niveau::depuis_version_gwt)]
    pub gwt_version: Option<u32>,
    /// Module de départ (répétable)
    #[arg(long)]
    pub module: Vec<String>,
    /// Vérifie aussi le code client des bibliothèques
    #[arg(long)]
    pub verifier_libs: bool,
    /// Diagnostics des bibliothèques en erreur
    #[arg(long)]
    pub libs_strictes: bool,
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
