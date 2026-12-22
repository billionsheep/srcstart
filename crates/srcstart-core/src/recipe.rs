//! Presets are embedded in the CLI so an installed binary works outside the checkout.
use crate::{
    AppManifest, detect,
    manifest::{Window, validate_id},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub runtime: Option<String>,
    pub entry: Option<PathBuf>,
    pub timeout_secs: Option<u64>,
    pub window: Window,
}

pub fn all() -> Result<Vec<Recipe>> {
    macro_rules! presets {
        ($($name:literal),+) => {
            [$(include_str!(concat!("../../../recipes/",$name,".toml"))),+]
        };
    }
    presets!(
        "csv-lens",
        "paper",
        "json-tidy",
        "uuid",
        "it-tools",
        "drawio",
        "markdown-it",
        "mermaid",
        "clippy",
        "patterns"
    )
    .into_iter()
    .map(|text| Ok(toml::from_str(text)?))
    .collect()
}

pub fn lookup(id: &str) -> Result<Recipe> {
    validate_id(id)?;
    all()?
        .into_iter()
        .find(|r| r.id == id)
        .with_context(|| format!("unknown recipe {id}. Run srcstart recipes"))
}

pub fn builtin(source: &str) -> Option<(&'static str, &'static str)> {
    match source {
        "builtin:csv-lens" => Some(("app.py", include_str!("../../../recipes/csv-lens/app.py"))),
        "builtin:json-tidy" => Some((
            "main.py",
            include_str!("../../../recipes/json-tidy/main.py"),
        )),
        "builtin:paper" => Some((
            "index.html",
            include_str!("../../../fixtures/static-hello/index.html"),
        )),
        "builtin:uuid" => Some((
            "server.mjs",
            include_str!("../../../fixtures/node-web-tool/server.mjs"),
        )),
        _ => None,
    }
}

impl Recipe {
    pub fn resolve(&self, root: &Path) -> Result<AppManifest> {
        let target = if let Some((entry, _)) = builtin(&self.source) {
            root.join(entry)
        } else if let Some(path) = &self.entry {
            root.join(path)
        } else {
            root.to_owned()
        };
        ensure!(
            target.canonicalize()?.starts_with(root.canonicalize()?),
            "recipe entry outside source"
        );
        let mut app = detect::inspect(&target)?;
        app.id = self.id.clone();
        app.name = self.name.clone();
        app.window = self.window.clone();
        app.timeout_secs = self.timeout_secs;
        app.validate()?;
        Ok(app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shipped_recipes_are_unique_and_resolvable() {
        let recipes = all().unwrap();
        let mut ids = std::collections::HashSet::new();
        for recipe in &recipes {
            assert!(ids.insert(recipe.id.clone()));
            assert_eq!(lookup(&recipe.id).unwrap().name, recipe.name);
            if let Some((name, body)) = builtin(&recipe.source) {
                let root = tempfile::tempdir().unwrap();
                std::fs::write(root.path().join(name), body).unwrap();
                assert_eq!(recipe.resolve(root.path()).unwrap().id, recipe.id);
            } else {
                assert!(crate::source::repo_id(&recipe.source).is_ok());
            }
        }
        assert!(ids.len() >= 6);
    }
}
