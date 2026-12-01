mod cli;
// Consommé par les tâches suivantes (index, analyse).
#[allow(dead_code)]
mod gwtxml;
mod sources;

fn fork_ou_sortie(cli: &cli::Cli) -> sources::Contenu {
    match sources::lire(&cli.fork) {
        Ok(c) if c.a_du_java() => c,
        Ok(_) => {
            eprintln!(
                "erreur : le fork ne contient aucun fichier .java : {}",
                cli.fork.display()
            );
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("erreur : fork : {e}");
            std::process::exit(2);
        }
    }
}

fn main() {
    let cli = cli::parse_args();
    let _fork = fork_ou_sortie(&cli);
}
