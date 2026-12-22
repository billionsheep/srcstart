use anyhow::Result;
use clap::{Parser, Subcommand};
use srcstart_core::{Paths, bundle, detect};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Run local web projects as native desktop apps")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print a resolved app.toml without executing project code.
    Inspect { target: PathBuf },
    /// Package a local project with the prebuilt native runner.
    Install { target: PathBuf },
    /// List installed app IDs, names and sources.
    List,
    /// Remove an installed launcher and its registration.
    Uninstall { id: String },
}

fn main() -> Result<()> {
    let paths = Paths::discover()?;
    match Cli::parse().command {
        Command::Inspect { target } => print!("{}", detect::inspect(&target)?.to_toml()?),
        Command::Install { target } => {
            let app = detect::inspect(&target)?;
            let path = bundle::install(&paths, &app)?;
            println!("Installed {} at {}", app.id, path.display());
        }
        Command::List => {
            for app in bundle::list(&paths)? {
                println!("{}\t{}\t{}", app.id, app.name, app.root.display());
            }
        }
        Command::Uninstall { id } => {
            bundle::uninstall(&paths, &id)?;
            println!("Uninstalled {id}");
        }
    }
    Ok(())
}
