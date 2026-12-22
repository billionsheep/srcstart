use anyhow::{Context, Result};
use srcstart_core::{AppManifest, port};
use std::{env, path::PathBuf};

fn main() -> Result<()> {
    let file = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .context("expected path to app.toml")?;
    let app = AppManifest::read(&file)?;
    app.validate()?;
    println!("{} preferred port {}", app.name, port::preferred(&app.id));
    Ok(())
}
