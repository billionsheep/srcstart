//! Publish a prebuilt runner and a manifest. No toolchain or backend execution.
use crate::{AppManifest, Paths, icon, manifest::validate_id};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[cfg(windows)]
mod shortcut;

pub fn runner_name() -> &'static str {
    if cfg!(windows) {
        "srcstart-runner.exe"
    } else {
        "srcstart-runner"
    }
}

pub fn runner() -> Result<PathBuf> {
    let path = env::current_exe()?.with_file_name(runner_name());
    ensure!(
        path.is_file(),
        "missing prebuilt runner at {}",
        path.display()
    );
    Ok(path)
}

fn registration(paths: &Paths, id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(paths.home.join("apps").join(format!("{id}.toml")))
}

pub fn lookup(paths: &Paths, id: &str) -> Result<AppManifest> {
    let app = AppManifest::read(&registration(paths, id)?)?;
    app.validate()?;
    ensure!(app.id == id, "invalid registration for {id}");
    Ok(app)
}

pub fn list(paths: &Paths) -> Result<Vec<AppManifest>> {
    let dir = paths.home.join("apps");
    let mut apps = Vec::new();
    if dir.is_dir() {
        for item in fs::read_dir(dir)? {
            let path = item?.path();
            if path.extension().is_some_and(|ext| ext == "toml") {
                let id = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .context("bad app id")?;
                apps.push(lookup(paths, id)?);
            }
        }
    }
    apps.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(apps)
}

pub fn destination(paths: &Paths, app: &AppManifest) -> PathBuf {
    if cfg!(target_os = "macos") {
        paths.apps.join(format!("{}.app", app.name))
    } else if cfg!(windows) {
        paths.apps.join(format!("{}.lnk", app.name))
    } else {
        paths.apps.join(format!("srcstart-{}.desktop", app.id))
    }
}

fn payload(paths: &Paths, app: &AppManifest) -> PathBuf {
    if cfg!(target_os = "macos") {
        destination(paths, app)
    } else {
        paths.home.join("bundles").join(&app.id)
    }
}

pub fn icon_path(paths: &Paths, app: &AppManifest) -> PathBuf {
    let name = if cfg!(target_os = "macos") {
        "Contents/Resources/AppIcon.icns"
    } else if cfg!(windows) {
        "AppIcon.ico"
    } else {
        "AppIcon.png"
    };
    payload(paths, app).join(name)
}

pub fn executable(paths: &Paths, app: &AppManifest) -> PathBuf {
    let dir = payload(paths, app);
    if cfg!(target_os = "macos") {
        dir.join("Contents/MacOS")
    } else {
        dir
    }
    .join(runner_name())
}

#[cfg(target_os = "macos")]
pub fn write_macos(dir: &Path, app: &AppManifest, binary: &Path) -> Result<()> {
    let contents = dir.join("Contents");
    let resources = contents.join("Resources");
    let macos = contents.join("MacOS");
    fs::create_dir_all(&macos)?;
    fs::create_dir_all(&resources)?;
    // codesign changes the executable. A hard link could modify every other install.
    fs::copy(binary, macos.join(runner_name()))?;
    fs::write(resources.join("app.toml"), app.to_toml()?)?;
    let mut icon_app = app.clone();
    if icon_app.root.is_relative() {
        icon_app.root = resources.join(&icon_app.root);
    }
    fs::write(
        resources.join("AppIcon.icns"),
        icon::icns(&icon::render(&icon_app)?)?,
    )?;
    let fields = serde_json::json!({
        "CFBundleDisplayName": app.name, "CFBundleName": app.name,
        "CFBundleExecutable": runner_name(), "CFBundleIconFile": "AppIcon.icns",
        "CFBundleIdentifier": format!("dev.srcstart.app.{}", app.id),
        "CFBundleInfoDictionaryVersion": "6.0", "CFBundlePackageType": "APPL",
        "CFBundleVersion": "1", "CFBundleShortVersionString": env!("CARGO_PKG_VERSION"),
        "LSUIElement": false, "NSHighResolutionCapable": true,
        "NSAppTransportSecurity": {"NSAllowsLocalNetworking": true}
    });
    plist::to_file_xml(contents.join("Info.plist"), &fields)?;
    sign(dir)
}

#[cfg(target_os = "macos")]
fn sign(dir: &Path) -> Result<()> {
    let status = std::process::Command::new("/usr/bin/codesign")
        .args(["--force", "--deep", "-s", "-"])
        .arg(dir)
        .output()?;
    ensure!(
        status.status.success(),
        "codesign failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn launcher(dir: &Path, app: &AppManifest) -> String {
    let bin = dir.join(runner_name());
    let quoted = bin
        .display()
        .to_string()
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace('`', "\\\\`")
        .replace('%', "%%");
    let icon = dir.join("AppIcon.png");
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\"\nIcon={}\nTerminal=false\nCategories=Utility;\n",
        app.name,
        quoted,
        icon.display()
    )
}

#[cfg(not(target_os = "macos"))]
fn write_native(dir: &Path, app: &AppManifest, binary: &Path) -> Result<()> {
    fs::create_dir(dir)?;
    fs::copy(binary, dir.join(runner_name()))?;
    fs::write(dir.join("app.toml"), app.to_toml()?)?;
    let image = icon::render(app)?;
    if cfg!(windows) {
        fs::write(dir.join("AppIcon.ico"), icon::ico(&image)?)?;
    } else {
        fs::write(dir.join("AppIcon.png"), icon::png(&image)?)?;
    }
    Ok(())
}

pub fn install(paths: &Paths, app: &AppManifest) -> Result<PathBuf> {
    publish(paths, app, false)
}

pub(crate) fn replace(paths: &Paths, app: &AppManifest) -> Result<PathBuf> {
    let old = lookup(paths, &app.id)?;
    ensure!(app.name == old.name, "a name change requires a new install");
    verify_ownership(paths, &old)?;
    publish(paths, app, true)
}

fn publish(paths: &Paths, app: &AppManifest, replace: bool) -> Result<PathBuf> {
    use std::io::Write;
    app.validate()?;
    let binary = runner()?;
    let dest = destination(paths, app);
    let bundle = payload(paths, app);
    let db = registration(paths, &app.id)?;
    for path in [&db, &dest, &bundle] {
        ensure!(
            path.try_exists()? == replace && !path.is_symlink(),
            "already exists: {}",
            path.display()
        );
    }
    let parent = bundle.parent().context("missing bundle directory")?;
    let registry = db.parent().context("missing registry directory")?;
    fs::create_dir_all(parent)?;
    fs::create_dir_all(registry)?;
    fs::create_dir_all(&paths.apps)?;
    let mut record = tempfile::NamedTempFile::new_in(registry)?;
    record.write_all(app.to_toml()?.as_bytes())?;
    let staging = tempfile::tempdir_in(parent)?;
    let staged = staging
        .path()
        .join(bundle.file_name().context("invalid bundle name")?);
    #[cfg(target_os = "macos")]
    write_macos(&staged, app, &binary)?;
    #[cfg(not(target_os = "macos"))]
    write_native(&staged, app, &binary)?;

    if replace {
        let backup = staging.path().join("previous");
        fs::rename(&bundle, &backup)?;
        if let Err(e) = fs::rename(&staged, &bundle) {
            fs::rename(&backup, &bundle)?;
            return Err(e.into());
        }
        if let Err(e) = record.persist(&db) {
            fs::rename(&bundle, &staged)?;
            fs::rename(&backup, &bundle)?;
            return Err(e.into());
        }
        return Ok(dest);
    }
    record.persist_noclobber(&db)?;
    if let Err(e) = fs::rename(&staged, &bundle) {
        fs::remove_file(db)?;
        return Err(e.into());
    }
    #[cfg(windows)]
    let published = shortcut::create(&bundle, &dest);
    #[cfg(not(any(target_os = "macos", windows)))]
    let published = (|| -> Result<()> {
        let mut shortcut = tempfile::NamedTempFile::new_in(&paths.apps)?;
        shortcut.write_all(launcher(&bundle, app).as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            shortcut
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o755))?;
        }
        shortcut.persist_noclobber(&dest)?;
        Ok(())
    })();
    #[cfg(not(target_os = "macos"))]
    if let Err(e) = published {
        fs::remove_dir_all(bundle)?;
        fs::remove_file(db)?;
        return Err(e);
    }
    Ok(dest)
}

pub(crate) fn verify_ownership(paths: &Paths, app: &AppManifest) -> Result<()> {
    let bundle = payload(paths, app);
    let manifest = if cfg!(target_os = "macos") {
        bundle.join("Contents/Resources/app.toml")
    } else {
        bundle.join("app.toml")
    };
    if bundle.try_exists()? {
        ensure!(
            !bundle.is_symlink() && AppManifest::read(&manifest)? == *app,
            "bundle identity changed, refusing to remove {}",
            bundle.display()
        );
    }
    #[cfg(not(target_os = "macos"))]
    {
        let dest = destination(paths, app);
        if dest.try_exists()? {
            ensure!(!dest.is_symlink(), "launcher was replaced");
            #[cfg(windows)]
            shortcut::verify(&bundle, &dest)?;
            #[cfg(not(windows))]
            ensure!(
                fs::read_to_string(&dest)? == launcher(&bundle, app),
                "launcher was replaced"
            );
        }
    }
    Ok(())
}

pub fn uninstall(paths: &Paths, id: &str) -> Result<()> {
    let app = lookup(paths, id)?;
    verify_ownership(paths, &app)?;
    let bundle = payload(paths, &app);
    #[cfg(not(target_os = "macos"))]
    {
        let dest = destination(paths, &app);
        if dest.try_exists()? {
            fs::remove_file(dest)?;
        }
    }
    if bundle.try_exists()? {
        fs::remove_dir_all(bundle)?;
    }
    fs::remove_file(registration(paths, id)?)?;
    Ok(())
}

/// Package the manager with its sibling runner, preserving the two-binary layout.
#[cfg(target_os = "macos")]
pub fn studio(output: &Path) -> Result<()> {
    ensure!(
        output.extension().is_some_and(|s| s == "app"),
        "Studio output must end in .app"
    );
    ensure!(
        !output.try_exists()? && !output.is_symlink(),
        "output already exists"
    );
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path().join("SrcStart.app");
    let contents = dir.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    fs::create_dir_all(&macos)?;
    fs::create_dir_all(&resources)?;
    fs::copy(env::current_exe()?, macos.join("srcstart"))?;
    fs::copy(runner()?, macos.join(runner_name()))?;
    fs::write(resources.join("AppIcon.icns"), icon::studio_icns()?)?;
    let fields = serde_json::json!({
        "CFBundleName":"SrcStart","CFBundleDisplayName":"SrcStart",
        "CFBundleExecutable":"srcstart","CFBundleIconFile":"AppIcon.icns",
        "CFBundleIdentifier":"dev.srcstart.studio","CFBundlePackageType":"APPL",
        "CFBundleShortVersionString":env!("CARGO_PKG_VERSION"),"CFBundleVersion":"1",
        "NSHighResolutionCapable":true,"LSUIElement":false
    });
    plist::to_file_xml(contents.join("Info.plist"), &fields)?;
    sign(&dir)?;
    fs::rename(dir, output)?;
    Ok(())
}
