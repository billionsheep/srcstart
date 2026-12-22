//! Portable bundles resolve their source relative to Resources on the recipient's Mac.
use anyhow::Result;
use std::path::Path;

#[cfg(target_os = "macos")]
pub fn installed(paths: &crate::Paths, id: &str, output: &Path) -> Result<()> {
    use crate::{bundle, detect, source};
    use anyhow::ensure;
    let app = bundle::lookup(paths, id)?;
    ensure!(
        source::kind(paths, &app)? == source::Kind::Local,
        "Pack requires a local project"
    );
    let target = match &app.single_file {
        Some(file) => {
            let path = app.root.join(file);
            ensure!(!path.is_symlink() && path.is_file(), "script has moved");
            path
        }
        None => app.root.clone(),
    };
    ensure!(
        detect::inspect(&target)?.id == app.id,
        "project identity changed"
    );
    export(&target, output)
}

#[cfg(not(target_os = "macos"))]
pub fn export(_target: &Path, _output: &Path) -> Result<()> {
    anyhow::bail!("signed .app export requires macOS")
}

#[cfg(target_os = "macos")]
pub fn export(target: &Path, output: &Path) -> Result<()> {
    use crate::{bundle, detect};
    use anyhow::{Context, ensure};
    use std::{fs, process::Command};
    let mut app = detect::inspect(target)?;
    ensure!(
        !output.try_exists()? && !output.is_symlink(),
        "output already exists"
    );
    let zip = output.extension().is_some_and(|s| s == "zip");
    ensure!(
        zip || output.extension().is_some_and(|s| s == "app"),
        "expected .zip or .app output"
    );
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    ensure!(
        app.env.keys().all(|key| {
            let key = key.to_ascii_uppercase();
            !["TOKEN", "PASSWORD", "SECRET", "PRIVATE_KEY", "API_KEY"]
                .iter()
                .any(|name| key.contains(name))
        }),
        "portable manifests cannot embed credentials. Remove secret values from srcstart.toml"
    );
    let stage = tempfile::tempdir_in(parent.canonicalize()?)?;
    let bundle_path = stage.path().join(format!("{}.app", app.name));
    let source = bundle_path.join("Contents/Resources/Source");
    fs::create_dir_all(&source)?;
    if target.is_file() {
        // A script in Downloads must never bring the whole directory with it.
        let name = target.file_name().context("invalid target file")?;
        ensure!(
            target.canonicalize()?.parent() == Some(app.root.as_path()),
            "unexpected entry path"
        );
        fs::copy(target, source.join(name))?;
        if let Some(icon) = &app.icon {
            let path = app.root.join(icon).canonicalize()?;
            ensure!(
                path.starts_with(&app.root)
                    && icon
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                "invalid icon"
            );
            fs::create_dir_all(source.join(icon).parent().unwrap())?;
            fs::copy(path, source.join(icon))?;
        }
    } else {
        let excluded_root = stage.path().to_owned();
        let walk = ignore::WalkBuilder::new(&app.root)
            .require_git(false)
            .git_global(false)
            .parents(false)
            .follow_links(false)
            .filter_entry(move |entry| {
                let name = entry.file_name().to_string_lossy();
                entry.depth() == 0 || (!excluded(&name) && entry.path() != excluded_root)
            })
            .build();
        for item in walk {
            let path = item?.into_path();
            if path.is_symlink() || !path.is_file() {
                continue;
            }
            let dest = source.join(path.strip_prefix(&app.root)?);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::copy(path, dest)?;
        }
    }
    if let Some(entry) = &app.entry {
        ensure!(
            source.join(entry).is_file(),
            "entry missing from export. Check ignore rules"
        );
    }
    app.root = "Source".into();
    bundle::write_macos(&bundle_path, &app, &bundle::runner()?)?;
    let status = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep"])
        .arg(&bundle_path)
        .status()?;
    ensure!(
        status.success(),
        "portable bundle failed signature verification"
    );
    let product = if zip {
        let archive = stage.path().join("portable.zip");
        let status = Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--norsrc", "--keepParent"])
            .arg(&bundle_path)
            .arg(&archive)
            .status()?;
        ensure!(status.success(), "could not archive portable app");
        archive
    } else {
        bundle_path
    };
    fs::rename(product, output)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn excluded(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "node_modules"
                | "target"
                | "__pycache__"
                | "srcstart.toml"
                | "credentials.json"
                | "id_rsa"
                | "id_ed25519"
        )
        || [
            ".pem", ".key", ".p12", ".pfx", ".pyc", ".app", ".dmg", ".zip", ".log",
        ]
        .iter()
        .any(|s| name.ends_with(s))
}
