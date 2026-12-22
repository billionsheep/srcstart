//! Construct a launch command without writing virtualenvs or node_modules into the project.
use crate::{AppManifest, Paths, Stack, detect::package_manager};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub fn user_path() -> Result<std::ffi::OsString> {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut dirs = env::split_paths(&path).collect::<Vec<_>>();
    // LaunchServices supplies a minimal PATH. Include standard user-installed runtimes.
    if cfg!(target_os = "macos") {
        if let Some(home) = env::home_dir() {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".volta/bin"));
        }
        dirs.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
    }
    Ok(env::join_paths(dirs)?)
}

fn command(program: &str, root: &Path) -> Result<Command> {
    // Windows does not apply PATHEXT when CreateProcess searches for an
    // executable. Node installers commonly provide npm.cmd alongside node.exe.
    #[cfg(windows)]
    let program = if matches!(program, "npm" | "pnpm" | "yarn") {
        env::split_paths(&user_path()?)
            .filter(|dir| dir.is_absolute())
            .flat_map(|dir| ["exe", "cmd"].map(|ext| dir.join(format!("{program}.{ext}"))))
            .find(|path| path.is_file())
            .with_context(|| format!("{program} missing from PATH"))?
    } else {
        PathBuf::from(program)
    };
    let mut cmd = Command::new(program);
    cmd.current_dir(root)
        .env("PATH", user_path()?)
        .env_remove("VIRTUAL_ENV")
        .env_remove("PYTHONHOME")
        .env_remove("PYTHONPATH")
        .env("PYTHONNOUSERSITE", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONUNBUFFERED", "1");
    Ok(cmd)
}

/// Copy regular project files only. Never traverse a symlink into a parent or
/// reuse package-manager output from a different machine.
pub fn copy_project(src: &Path, dest: &Path) -> Result<()> {
    let mut stack = vec![(src.to_owned(), dest.to_owned())];
    while let Some((from, to)) = stack.pop() {
        ensure!(!to.is_symlink(), "unsafe destination {}", to.display());
        fs::create_dir_all(&to)?;
        for item in fs::read_dir(&from)? {
            let item = item?;
            let name = item.file_name();
            if matches!(
                name.to_str(),
                Some(
                    ".git"
                        | ".venv"
                        | "node_modules"
                        | "__pycache__"
                        | ".DS_Store"
                        | ".srcstart-test-home"
                        | "target"
                )
            ) {
                continue;
            }
            let path = item.path();
            if path == dest {
                continue;
            }
            let out = to.join(name);
            let kind = item.file_type()?;
            if kind.is_dir() {
                stack.push((path, out));
            } else if kind.is_file() {
                ensure!(!out.is_symlink(), "unsafe destination {}", out.display());
                fs::copy(&path, &out).with_context(|| format!("copy {}", path.display()))?;
            }
        }
    }
    Ok(())
}

fn node_root(
    app: &AppManifest,
    env: &Path,
    setup: &mut impl FnMut(&str, Command) -> Result<()>,
) -> Result<PathBuf> {
    let manifest = app.root.join("package.json");
    if !manifest.exists() {
        return Ok(app.root.clone());
    }
    let package: serde_json::Value = serde_json::from_slice(&fs::read(manifest)?)?;
    if !["dependencies", "devDependencies", "optionalDependencies"]
        .iter()
        .any(|key| package[*key].as_object().is_some_and(|m| !m.is_empty()))
    {
        return Ok(app.root.clone());
    }
    let manager = package_manager(&app.root);
    let work = env.join("node");
    ensure!(
        !work.starts_with(&app.root) || app.root != work,
        "invalid node workspace"
    );
    copy_project(&app.root, &work)?;
    let mut inputs = Vec::new();
    for name in [
        "package.json",
        "package-lock.json",
        "pnpm-lock.yaml",
        "bun.lock",
        "bun.lockb",
        "yarn.lock",
    ] {
        let path = app.root.join(name);
        if path.is_file() {
            inputs.extend(fs::read(path)?);
        }
    }
    fs::create_dir_all(env)?;
    let stamp = env.join("installed-inputs");
    if !work.join("node_modules").is_dir() || fs::read(&stamp).ok().as_ref() != Some(&inputs) {
        let mut cmd = command(manager, &work)?;
        if manager == "npm" {
            cmd.arg(if app.root.join("package-lock.json").is_file() {
                "ci"
            } else {
                "install"
            })
            .args(["--no-audit", "--no-fund"]);
        } else {
            cmd.arg("install");
        }
        setup("Installing Node dependencies", cmd)?;
        fs::write(stamp, inputs)?;
    }
    Ok(work)
}

fn python(
    app: &AppManifest,
    env: &Path,
    setup: &mut impl FnMut(&str, Command) -> Result<()>,
) -> Result<Command> {
    let args = &app.command[2..];
    let pep = app.entry.as_ref().is_some_and(|path| {
        fs::read_to_string(app.root.join(path))
            .is_ok_and(|s| s.lines().any(|l| l.trim() == "# /// script"))
    });
    if pep && args.len() == 1 {
        let mut cmd = command("uv", &app.root)?;
        cmd.args(["run", "--no-project", "--script"]).args(args);
        return Ok(cmd);
    }
    let venv = env.join("venv");
    let bin = venv.join(if cfg!(windows) { "Scripts" } else { "bin" });
    let py = bin.join(if cfg!(windows) {
        "python.exe"
    } else {
        "python"
    });
    if !py.is_file() {
        fs::create_dir_all(env)?;
        let mut cmd = command("uv", &app.root)?;
        cmd.args(["venv", "--allow-existing"]).arg(&venv);
        setup("Creating an isolated Python environment", cmd)?;
    }
    let mut deps = command("uv", &app.root)?;
    deps.args(["pip", "install", "--python"]).arg(&py);
    let mut required = false;
    for file in ["requirements.txt", "pyproject.toml"] {
        if app.root.join(file).is_file() {
            deps.args(["-r", file]);
            required = true;
        }
    }
    if !required {
        match app.stack {
            Stack::Streamlit => {
                deps.arg("streamlit");
            }
            Stack::Fastapi => {
                deps.args(["fastapi", "uvicorn"]);
            }
            Stack::Flask => {
                deps.arg("flask");
            }
            Stack::Gradio => {
                deps.arg("gradio");
            }
            _ => {}
        }
    }
    setup("Resolving Python dependencies", deps)?;
    let mut cmd = command(py.to_str().context("invalid Python path")?, &app.root)?;
    cmd.env("VIRTUAL_ENV", &venv).env(
        "PATH",
        env::join_paths(std::iter::once(bin).chain(env::split_paths(&user_path()?)))?,
    );
    if args.len() > 1 {
        cmd.arg("-m");
    }
    cmd.args(args);
    Ok(cmd)
}

pub(super) fn prepare(
    paths: &Paths,
    app: &AppManifest,
    port: u16,
    mut setup: impl FnMut(&str, Command) -> Result<()>,
) -> Result<Command> {
    let data = paths.home.join("data").join(&app.id);
    fs::create_dir_all(&data)?;
    let env = paths.home.join("envs").join(&app.id);
    let value = port.to_string();
    let expand = |s: &String| s.replace("{PORT}", &value);
    let mut resolved = app.clone();
    resolved.command = app.command.iter().map(expand).collect();
    let argv = &resolved.command;
    let mut cmd = if matches!(
        app.stack,
        Stack::Python
            | Stack::Streamlit
            | Stack::Flask
            | Stack::Gradio
            | Stack::Fastapi
            | Stack::Pep723
    ) && argv.len() > 2
        && argv[..2] == ["uv", "run"]
    {
        python(&resolved, &env, &mut setup)?
    } else {
        let root = if matches!(
            app.stack,
            Stack::Node | Stack::Vite | Stack::Next | Stack::Astro
        ) {
            node_root(app, &env, &mut setup)?
        } else {
            app.root.clone()
        };
        let program = if cfg!(windows) && argv[0] == "python3" {
            "python"
        } else {
            &argv[0]
        };
        let mut cmd = command(program, &root)?;
        cmd.args(&argv[1..]);
        cmd
    };
    if let Some(arg) = &app.port_arg {
        if arg.contains("{PORT}") {
            cmd.arg(expand(arg));
        } else {
            cmd.args([arg, &value]);
        }
    }
    for (k, v) in &app.env {
        cmd.env(k, expand(v));
    }
    cmd.env("SRCSTART_DATA_DIR", data)
        .env("HOST", "127.0.0.1")
        .env("PORT", &value)
        .env(&app.port_env, &value);
    Ok(cmd)
}
