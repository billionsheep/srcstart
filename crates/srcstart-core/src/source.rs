//! Local projects, managed one-branch clones and embedded recipe sources.
use crate::{
    AppManifest, Paths, bundle, detect,
    manifest::validate_id,
    recipe::{self, Recipe},
    supervisor,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use url::Url;

pub fn repo_id(input: &str) -> Result<String> {
    let url = Url::parse(input)?;
    ensure!(
        url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "use a repository URL without credentials, query or fragment"
    );
    if input.starts_with("file:///") {
        ensure!(url.host().is_none(), "expected local file URL");
        let path = url
            .to_file_path()
            .map_err(|_| anyhow::anyhow!("invalid local repo path"))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("missing repo name")?;
        return Ok(detect::slug(name));
    }
    let raw = input
        .strip_prefix("https://github.com/")
        .context("expected https://github.com/owner/repo")?;
    let raw = raw.strip_suffix('/').unwrap_or(raw);
    let (owner, repo) = raw.split_once('/').context("missing GitHub repository")?;
    let name = repo.strip_suffix(".git").unwrap_or(repo);
    ensure!(
        !owner.is_empty()
            && !owner.starts_with('-')
            && !owner.ends_with('-')
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !name.is_empty()
            && !matches!(name, "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
        "expected a GitHub owner and repository without a subpath"
    );
    Ok(detect::slug(name))
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(root)
        .env("PATH", crate::runtime::user_path()?)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .args(args)
        .output()
        .context("Git is required for repository installs. Run srcstart doctor")?;
    ensure!(
        out.status.success(),
        "Git failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

struct Source {
    id: String,
    url: String,
    recipe: Option<Recipe>,
}

impl Source {
    fn parse(target: &str) -> Result<Self> {
        if let Some(id) = target.strip_prefix("recipe:") {
            let r = recipe::lookup(id)?;
            if recipe::builtin(&r.source).is_none() {
                repo_id(&r.source)?;
            }
            return Ok(Self {
                id: id.into(),
                url: r.source.clone(),
                recipe: Some(r),
            });
        }
        Ok(Self {
            id: repo_id(target)?,
            url: target.into(),
            recipe: None,
        })
    }

    fn obtain(&self, parent: &Path) -> Result<PathBuf> {
        let root = parent.join(&self.id);
        if let Some((name, body)) = recipe::builtin(&self.url) {
            fs::create_dir(&root)?;
            fs::write(root.join(name), body)?;
        } else {
            git(
                parent,
                &[
                    "clone",
                    "--depth",
                    "1",
                    "--single-branch",
                    "--no-tags",
                    "--",
                    &self.url,
                    &self.id,
                ],
            )?;
        }
        Ok(root)
    }

    fn resolve(&self, root: &Path) -> Result<AppManifest> {
        if let Some(r) = &self.recipe {
            return r.resolve(root);
        }
        let mut app = detect::inspect(root)?;
        app.id = self.id.clone();
        Ok(app)
    }

    fn check_clean(&self, root: &Path) -> Result<()> {
        ensure!(
            root.is_dir() && !root.is_symlink(),
            "invalid managed source"
        );
        let clean = if let Some((name, body)) = recipe::builtin(&self.url) {
            fs::read_dir(root)?.count() == 1 && fs::read_to_string(root.join(name))? == body
        } else {
            root.join(".git").is_dir()
                && git(root, &["remote", "get-url", "origin"])? == self.url
                && git(
                    root,
                    &[
                        "status",
                        "--porcelain",
                        "--ignored",
                        "--untracked-files=all",
                    ],
                )?
                .is_empty()
        };
        ensure!(
            clean,
            "managed source has local changes. Preserve them before updating or uninstalling {}",
            self.id
        );
        Ok(())
    }
}

pub fn install(paths: &Paths, target: &str) -> Result<(AppManifest, PathBuf)> {
    if !target.starts_with("recipe:") && !target.contains("://") {
        let app = detect::inspect(Path::new(target))?;
        let dest = bundle::install(paths, &app)?;
        return Ok((app, dest));
    }
    let source = Source::parse(target)?;
    let sources = paths.home.join("sources");
    fs::create_dir_all(&sources)?;
    let root = sources.join(&source.id);
    let marker = sources.join(format!("{}.source", source.id));
    ensure!(
        !root.try_exists()? && !root.is_symlink() && !marker.try_exists()? && !marker.is_symlink(),
        "source already installed: {}",
        source.id
    );
    let staging = tempfile::tempdir_in(&sources)?;
    let staged = source.obtain(staging.path())?;
    let mut owned = fs::File::create_new(&marker)?;
    use std::io::Write;
    owned.write_all(target.as_bytes())?;
    if let Err(e) = fs::rename(&staged, &root) {
        fs::remove_file(marker)?;
        return Err(e.into());
    }
    let result = (|| -> Result<_> {
        let app = source.resolve(&root)?;
        let dest = bundle::install(paths, &app)?;
        Ok((app, dest))
    })();
    if result.is_err() {
        fs::rename(&root, staged)?;
        fs::remove_file(marker)?;
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Local,
    Git,
    Builtin,
}

/// The library refresh must not run Git or scan an entire checkout. Update
/// and uninstall independently verify ownership and the working tree.
pub fn kind(paths: &Paths, app: &AppManifest) -> Result<Kind> {
    let marker = paths
        .home
        .join("sources")
        .join(format!("{}.source", app.id));
    if !marker.try_exists()? {
        return Ok(Kind::Local);
    }
    let source = Source::parse(&fs::read_to_string(marker)?)?;
    ensure!(source.id == app.id, "invalid source registration");
    Ok(if recipe::builtin(&source.url).is_some() {
        Kind::Builtin
    } else {
        Kind::Git
    })
}

fn managed(paths: &Paths, app: &AppManifest) -> Result<Option<(Source, PathBuf, PathBuf)>> {
    let sources = paths.home.join("sources");
    let marker = sources.join(format!("{}.source", app.id));
    if !marker.is_file() {
        return Ok(None);
    }
    let source = Source::parse(&fs::read_to_string(&marker)?)?;
    let root = sources.join(&app.id);
    ensure!(
        source.id == app.id && app.root.starts_with(root.canonicalize()?),
        "managed source does not match registration"
    );
    source.check_clean(&root)?;
    Ok(Some((source, root, marker)))
}

fn inactive(paths: &Paths, id: &str) -> Result<AppManifest> {
    let app = bundle::lookup(paths, id)?;
    supervisor::cleanup_stale(paths)?;
    ensure!(
        supervisor::state(paths, id).is_err(),
        "close {id} before changing it"
    );
    Ok(app)
}

pub fn update(paths: &Paths, id: &str) -> Result<AppManifest> {
    let old = inactive(paths, id)?;
    let (source, root, _) =
        managed(paths, &old)?.context("update requires a managed repository or recipe")?;
    let staging = tempfile::tempdir_in(paths.home.join("sources"))?;
    let staged = source.obtain(staging.path())?;
    source.resolve(&staged)?;
    source.check_clean(&root)?;
    let previous = staging.path().join(".previous");
    fs::rename(&root, &previous)?;
    let result = (|| -> Result<_> {
        fs::rename(&staged, &root)?;
        let next = source.resolve(&root)?;
        bundle::replace(paths, &next)?;
        Ok(next)
    })();
    if result.is_err() {
        if root.exists() {
            fs::rename(&root, staged)?;
        }
        fs::rename(previous, root)?;
    }
    result
}

#[cfg(target_os = "macos")]
fn clear_web_profiles(paths: &Paths, app: &AppManifest) -> Result<()> {
    // WKWebsiteDataStore identifiers are scoped to the calling app. A project
    // opened with "run" can have a second profile in the standalone runner.
    let web = paths.home.join("web").join(&app.id);
    let clear = |cmd: &mut Command| -> Result<()> {
        let result = cmd.output()?;
        ensure!(
            result.status.success(),
            "WebKit cleanup failed ({}): {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    };
    if web.join("wk-store").exists() {
        bundle::verify_ownership(paths, app)?;
        let signature = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(bundle::destination(paths, app))
            .status()?;
        ensure!(
            signature.success(),
            "invalid app signature, refusing to launch a data cleanup helper"
        );
        clear(Command::new(bundle::executable(paths, app)).arg("--clear-web-store"))?;
    }
    if web.join("wk-direct").exists() {
        clear(Command::new(bundle::runner()?).args(["--clear-web-store", &app.id]))?;
    }
    Ok(())
}

pub fn uninstall(paths: &Paths, id: &str, purge: bool) -> Result<()> {
    validate_id(id)?;
    let app = inactive(paths, id)?;
    let owned = managed(paths, &app)?;
    #[cfg(target_os = "macos")]
    if purge {
        clear_web_profiles(paths, &app)?;
    }
    bundle::uninstall(paths, id)?;
    if let Some((_, root, marker)) = owned {
        fs::remove_dir_all(root)?;
        fs::remove_file(marker)?;
    }
    for key in ["envs", "data", "web"] {
        if key != "envs" && !purge {
            continue;
        }
        let dir = paths.home.join(key).join(id);
        if dir.is_symlink() {
            bail!("refusing to follow {}", dir.display());
        }
        if dir.is_dir() {
            fs::remove_dir_all(dir)?;
        }
    }
    if purge {
        for suffix in ["log", "log.1"] {
            let log = paths.home.join("logs").join(format!("{id}.{suffix}"));
            if log.is_file() {
                fs::remove_file(log)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_whole_repositories() {
        for url in [
            "https://github.com/owner/My_repo.git",
            "https://github.com/owner/My_repo/",
        ] {
            assert_eq!(repo_id(url).unwrap(), "my-repo");
        }
        for url in [
            "http://github.com/u/r",
            "https://github.com.evil.com/u/r",
            "https://someone@github.com/u/r",
            "https://github.com/u/../x",
            "https://github.com/u/%2erepo",
            "https://github.com/u/r.git?token=secret",
            "https://github.com/u/r/tree/main",
            "file://remote/project",
            "--upload-pack=oops",
        ] {
            assert!(repo_id(url).is_err(), "{url}");
        }
    }
}
