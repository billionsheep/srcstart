use anyhow::Result;
use clap::{Parser, Subcommand};
use srcstart_core::{Paths, bundle, detect, doctor, supervisor};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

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
    /// Check local tools, WebView, storage and loopback binding.
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Open a project in a native window without installing it.
    Run { target: PathBuf },
    /// Run a supervised server in the foreground without a window.
    Serve { target: PathBuf },
    /// Print the latest log output.
    Logs { id: String },
    /// Ask the owner to stop the app and reap its process group.
    Stop { id: String },
    /// Remove an installed launcher and its registration.
    Uninstall { id: String },
}

fn main() -> Result<()> {
    if srcstart_core::supervisor::dispatch_guard()? {
        return Ok(());
    }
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
        Command::Doctor { json } => {
            let checks = doctor::checks(&paths);
            if json {
                println!("{}", serde_json::to_string_pretty(&checks)?);
            } else {
                for c in checks {
                    println!(
                        "[{}] {}  {}",
                        if c.ok { "ok" } else { "missing" },
                        c.name,
                        c.detail
                    );
                    if !c.ok {
                        println!("    {}", c.hint);
                    }
                }
            }
        }
        Command::Logs { id } => {
            print!("{}", supervisor::tail(&supervisor::log_path(&paths, &id)?)?)
        }
        Command::Stop { id } => {
            supervisor::request_stop(&paths, &id)?;
            println!("Stopped {id}");
        }
        Command::Run { target } => {
            let mut runner = std::process::Command::new(bundle::runner()?);
            runner.arg("--target").arg(target.canonicalize()?);
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                return Err(runner.exec().into());
            }
            #[cfg(windows)]
            anyhow::ensure!(runner.status()?.success(), "runner exited with an error");
        }
        Command::Serve { target } => {
            let app = detect::inspect(&target)?;
            let cancel = Arc::new(AtomicBool::new(false));
            let interrupt = cancel.clone();
            ctrlc::set_handler(move || interrupt.store(true, Ordering::Release))?;
            let mut service =
                supervisor::Supervisor::start(&paths, &app, cancel, |s| eprintln!("{s}"))?;
            println!("{}", service.url);
            while !service.stopping() {
                service.check_running()?;
                thread::sleep(Duration::from_millis(20));
            }
            service.shutdown()?;
        }
        Command::Uninstall { id } => {
            bundle::uninstall(&paths, &id)?;
            println!("Uninstalled {id}");
        }
    }
    Ok(())
}
