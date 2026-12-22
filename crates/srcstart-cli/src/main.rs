use anyhow::Result;
use srcstart_core::Paths;

fn main() -> Result<()> {
    let paths = Paths::discover()?;
    println!(
        "srcstart {}\nhome={}\napps={}",
        env!("CARGO_PKG_VERSION"),
        paths.home.display(),
        paths.apps.display()
    );
    Ok(())
}
