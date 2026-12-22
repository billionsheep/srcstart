//! Deterministic, read-only inspection. Never import or execute project code here.
use crate::{AppManifest, Stack, port::fnv1a};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn slug(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    if id.is_empty() {
        return format!("app-{:08x}", fnv1a(name.as_bytes()));
    }
    id.truncate(70);
    id.trim_end_matches('-').into()
}

fn first_file(root: &Path, candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|name| root.join(name).is_file())
        .map(PathBuf::from)
}

fn text(path: &Path) -> Result<&str> {
    path.to_str().context("project path is not UTF-8")
}

pub fn inspect(target: &Path) -> Result<AppManifest> {
    let target = target
        .canonicalize()
        .with_context(|| format!("open {}", target.display()))?;
    let directory = target.is_dir();
    let root = if directory {
        target.as_path()
    } else {
        target.parent().context("missing parent")?
    };
    let config = root.join("srcstart.toml");
    let name = if directory || config.exists() {
        root.file_name()
    } else {
        target.file_stem()
    }
    .and_then(|s| s.to_str())
    .context("missing project name")?;
    let mut app = if config.exists() {
        AppManifest::read(&config)?
    } else {
        let mut app = AppManifest::default();
        if directory {
            let py = first_file(root, &["app.py", "main.py", "server.py", "webui.py"]);
            if let Some(entry) = py {
                python(root, &entry, &mut app)?;
            } else if root.join("package.json").is_file() {
                node_project(root, &mut app)?;
            } else if root.join("index.html").is_file() {
                app.entry = Some("index.html".into());
                app.stack = Stack::StaticDir;
            } else {
                bail!(
                    "no supported project in {}. Add srcstart.toml with a command",
                    root.display()
                );
            }
        } else {
            let entry = Path::new(target.file_name().context("missing filename")?);
            app.entry = Some(entry.to_owned());
            match target.extension().and_then(|s| s.to_str()) {
                Some("html" | "htm") => app.stack = Stack::StaticDir,
                Some("py") => python(root, entry, &mut app)?,
                Some("js" | "mjs" | "cjs") => {
                    app.stack = Stack::Node;
                    app.command = vec!["node".into(), format!("./{}", text(entry)?)];
                }
                _ => bail!("unsupported file type: {}", target.display()),
            }
        }
        app
    };
    ensure!(
        app.root == Path::new("."),
        "srcstart.toml root must be the project directory"
    );
    app.root = root.to_owned();
    app.single_file = if directory {
        None
    } else {
        target.file_name().map(PathBuf::from)
    };
    if app.name.is_empty() {
        app.name = name.into();
    }
    if app.id.is_empty() {
        app.id = slug(&app.name);
    }
    if app.stack == Stack::StaticDir && app.entry.is_none() {
        app.entry = Some("index.html".into());
    }
    if let Some(entry) = &app.entry {
        let path = root
            .join(entry)
            .canonicalize()
            .with_context(|| format!("entry {}", entry.display()))?;
        ensure!(
            entry.is_relative() && path.starts_with(root) && path.is_file(),
            "entry must be a file inside the project"
        );
    }
    if app.icon.is_none() {
        app.icon = first_file(
            root,
            &[
                "icon.png",
                "icon.ico",
                "icon.svg",
                "app.png",
                "logo.png",
                "logo.svg",
                "favicon.png",
                "favicon.ico",
                "favicon.svg",
                "public/favicon.ico",
                "public/icon.svg",
            ],
        );
    }
    app.validate()?;
    Ok(app)
}

fn imports(src: &str, module: &str) -> bool {
    src.lines().any(|line| {
        let line = line.split('#').next().unwrap_or("").trim();
        let matches = |s: &str| s.split(['.', ' ', '\t']).next() == Some(module);
        if let Some(names) = line.strip_prefix("import ") {
            names.split(',').any(|name| matches(name.trim()))
        } else {
            line.strip_prefix("from ").is_some_and(matches)
        }
    })
}

fn python(root: &Path, entry: &Path, app: &mut AppManifest) -> Result<()> {
    let src = fs::read_to_string(root.join(entry))?;
    let pep = src.lines().any(|l| l.trim() == "# /// script");
    let name = text(entry)?;
    app.entry = Some(entry.to_owned());
    app.stack = if imports(&src, "streamlit") {
        Stack::Streamlit
    } else if imports(&src, "gradio") {
        app.env.insert("GRADIO_SERVER_PORT".into(), "{PORT}".into());
        app.env
            .insert("GRADIO_SERVER_NAME".into(), "127.0.0.1".into());
        Stack::Gradio
    } else if imports(&src, "fastapi") {
        Stack::Fastapi
    } else if imports(&src, "flask") {
        Stack::Flask
    } else if pep {
        Stack::Pep723
    } else {
        Stack::Python
    };
    let managed = pep
        || app.stack != Stack::Python
        || first_file(root, &["pyproject.toml", "requirements.txt"]).is_some();
    let mut cmd = if managed {
        vec!["uv", "run"]
    } else {
        vec!["python3"]
    };
    let asgi = format!("{}:app", text(entry.with_extension("").as_path())?);
    let file = format!("./{name}");
    match app.stack {
        Stack::Streamlit => cmd.extend([
            "streamlit",
            "run",
            &file,
            "--server.port",
            "{PORT}",
            "--server.address",
            "127.0.0.1",
            "--server.headless",
            "true",
        ]),
        Stack::Fastapi if !src.contains("uvicorn.run(") => {
            cmd.extend(["uvicorn", &asgi, "--port", "{PORT}", "--host", "127.0.0.1"])
        }
        Stack::Flask if !src.contains(".run(") => cmd.extend([
            "flask",
            "--app",
            &file,
            "run",
            "--port",
            "{PORT}",
            "--host",
            "127.0.0.1",
        ]),
        _ => cmd.push(&file),
    }
    app.command = cmd.into_iter().map(String::from).collect();
    Ok(())
}

pub fn package_manager(root: &Path) -> &'static str {
    if root.join("pnpm-lock.yaml").exists() {
        "pnpm"
    } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
        "bun"
    } else if root.join("yarn.lock").exists() {
        "yarn"
    } else {
        "npm"
    }
}

fn node_project(root: &Path, app: &mut AppManifest) -> Result<()> {
    let package: Value = serde_json::from_slice(&fs::read(root.join("package.json"))?)?;
    let scripts = &package["scripts"];
    let has = |dep: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|key| package[key][dep].is_string())
    };
    let dev = scripts["dev"].as_str().unwrap_or_default();
    let start = scripts["start"].as_str().unwrap_or_default();
    let uses = |tool: &str| {
        has(tool)
            || [dev, start]
                .iter()
                .any(|s| s.split_whitespace().any(|arg| arg == tool))
    };
    app.stack = if uses("next") {
        Stack::Next
    } else if uses("astro") {
        Stack::Astro
    } else if uses("vite") {
        Stack::Vite
    } else {
        Stack::Node
    };
    let task = if !dev.is_empty() && (app.stack != Stack::Node || start.is_empty()) {
        "dev"
    } else if !start.is_empty() {
        "start"
    } else if let Some(entry) =
        first_file(root, &["server.js", "server.mjs", "index.js", "index.mjs"])
    {
        app.command = vec!["node".into(), format!("./{}", text(&entry)?)];
        app.entry = Some(entry);
        return Ok(());
    } else {
        bail!("no start or dev script in package.json");
    };
    let manager = package_manager(root);
    let mut cmd = vec![manager, "run", task];
    if app.stack != Stack::Node {
        if manager == "npm" {
            cmd.push("--");
        }
        let host_arg = if app.stack == Stack::Next {
            "--hostname"
        } else {
            "--host"
        };
        cmd.extend(["--port", "{PORT}", host_arg, "127.0.0.1"]);
        if app.stack == Stack::Vite {
            cmd.push("--strictPort");
        }
    }
    app.command = cmd.into_iter().map(String::from).collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_real_samples_and_single_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        for (path, stack) in [
            ("static-hello", Stack::StaticDir),
            ("static-hello/index.html", Stack::StaticDir),
            ("py-http-tool", Stack::Python),
            ("py-uv-pep723/main.py", Stack::Pep723),
            ("node-web-tool", Stack::Node),
            ("node-web-tool/server.mjs", Stack::Node),
        ] {
            assert_eq!(inspect(&dir.join(path)).unwrap().stack, stack);
        }
    }

    #[test]
    fn python_imports_and_manifest_precedence() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let file = dir.join("app.py");
        for (line, stack) in [
            ("# import streamlit\nimport asyncio", Stack::Python),
            ("import streamlit as st", Stack::Streamlit),
            ("from gradio import Interface", Stack::Gradio),
            ("import os, fastapi", Stack::Fastapi),
            ("import flask", Stack::Flask),
        ] {
            fs::write(&file, line).unwrap();
            assert_eq!(inspect(dir).unwrap().stack, stack);
        }
        fs::write(&file, "print(123)").unwrap();
        for project in ["requirements.txt", "pyproject.toml"] {
            fs::write(dir.join(project), "").unwrap();
            assert_eq!(inspect(dir).unwrap().command[0], "uv");
            fs::remove_file(dir.join(project)).unwrap();
        }
        fs::write(
            dir.join("srcstart.toml"),
            "name = '优先'\ncommand = ['python3','app.py']",
        )
        .unwrap();
        let custom = inspect(&file).unwrap();
        assert_eq!(custom.stack, Stack::Custom);
        assert_eq!(custom.name, "优先");
        assert!(custom.id.starts_with("app-"));
    }

    #[test]
    fn detects_package_managers_and_frameworks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for (tool, stack) in [
            ("next", Stack::Next),
            ("vite", Stack::Vite),
            ("astro", Stack::Astro),
        ] {
            let package = serde_json::json!({"scripts":{"dev":format!("{tool} dev")}});
            fs::write(dir.join("package.json"), package.to_string()).unwrap();
            for (lock, manager) in [
                ("package-lock.json", "npm"),
                ("pnpm-lock.yaml", "pnpm"),
                ("bun.lock", "bun"),
            ] {
                fs::write(dir.join(lock), "").unwrap();
                let app = inspect(dir).unwrap();
                assert_eq!(app.stack, stack);
                assert_eq!(app.command[0], manager);
                assert!(app.command.contains(&"{PORT}".into()));
                fs::remove_file(dir.join(lock)).unwrap();
            }
        }
    }
}
