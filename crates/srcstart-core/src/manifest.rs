use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stack {
    #[default]
    Custom,
    StaticDir,
    Python,
    Pep723,
    Streamlit,
    Gradio,
    Fastapi,
    Flask,
    Node,
    Vite,
    Next,
    Astro,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Window {
    pub width: u32,
    pub height: u32,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            width: 1100,
            height: 760,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppManifest {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub stack: Stack,
    pub entry: Option<PathBuf>,
    /// Original single-file install. Pack must not collect unrelated siblings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub single_file: Option<PathBuf>,
    #[serde(deserialize_with = "command")]
    pub command: Vec<String>,
    pub port_env: String,
    pub port_arg: Option<String>,
    pub healthcheck_path: String,
    pub timeout_secs: Option<u64>,
    pub window: Window,
    pub icon: Option<PathBuf>,
    pub env: BTreeMap<String, String>,
}

impl Default for AppManifest {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            root: ".".into(),
            stack: Stack::Custom,
            entry: None,
            single_file: None,
            command: vec![],
            port_env: "PORT".into(),
            port_arg: None,
            healthcheck_path: "/".into(),
            timeout_secs: None,
            window: Window::default(),
            icon: None,
            env: BTreeMap::new(),
        }
    }
}

// Support human-authored quoted strings as well as unambiguous argv arrays.
// Never run the command through a shell.
fn command<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Command {
        Args(Vec<String>),
        Line(String),
    }
    match Command::deserialize(d)? {
        Command::Args(args) => Ok(args),
        Command::Line(line) => {
            shlex::split(&line).ok_or_else(|| D::Error::custom("invalid command quoting"))
        }
    }
}

pub fn validate_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id.len() <= 80
            && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "invalid app id: {id:?}"
    );
    Ok(())
}

impl AppManifest {
    pub fn read(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parse {}", path.display()))
    }

    /// Validate a resolved manifest before using any field in a path or command.
    pub fn validate(&self) -> Result<()> {
        validate_id(&self.id)?;
        ensure!(
            !self.name.trim().is_empty()
                && !matches!(self.name.as_str(), "." | "..")
                && self.name.len() <= 180
                && !self.name.contains(['/', '\\', ':'])
                && !self.name.chars().any(char::is_control),
            "invalid app name"
        );
        ensure!(
            self.healthcheck_path.starts_with('/')
                && !self.healthcheck_path.starts_with("//")
                && !self.healthcheck_path.contains('\\')
                && !self.healthcheck_path.chars().any(char::is_whitespace)
                && !self.healthcheck_path.chars().any(char::is_control),
            "invalid healthcheck_path"
        );
        ensure!(
            (240..=16384).contains(&self.window.width)
                && (160..=16384).contains(&self.window.height),
            "invalid window size"
        );
        if let Some(file) = &self.single_file {
            ensure!(
                file.file_name() == Some(file.as_os_str()),
                "invalid single-file target"
            );
        }
        if let Some(seconds) = self.timeout_secs {
            ensure!((1..=3600).contains(&seconds), "invalid timeout");
        }
        if self.stack != Stack::StaticDir {
            ensure!(
                self.command.first().is_some_and(|s| !s.trim().is_empty()),
                "missing command"
            );
        }
        ensure!(
            self.env
                .keys()
                .chain([&self.port_env])
                .all(|k| !k.is_empty() && !k.contains(['=', '\0'])),
            "invalid environment key"
        );
        ensure!(
            self.command
                .iter()
                .chain(self.env.values())
                .all(|s| !s.contains('\0')),
            "NUL in configuration"
        );
        Ok(())
    }

    pub fn to_toml(&self) -> Result<String> {
        self.validate()?;
        Ok(toml::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_to_bundle_round_trip() {
        let app: AppManifest = toml::from_str(
            r#"
            id = "a-tool"
            name = "工具"
            command = 'python3 "my app.py"'
            port_arg = "--port"
            [env]
            HOST = "127.0.0.1"
            [window]
            width = 950
        "#,
        )
        .unwrap();
        assert_eq!(app.command, ["python3", "my app.py"]);
        assert_eq!(app.window.height, 760);
        assert_eq!(
            toml::from_str::<AppManifest>(&app.to_toml().unwrap()).unwrap(),
            app
        );
    }

    #[test]
    fn rejects_unsafe_fields_and_typos() {
        for id in ["", "..", "x/../../etc", "a\\b"] {
            assert!(validate_id(id).is_err());
        }
        assert!(toml::from_str::<AppManifest>("comand = 'node'").is_err());
        let mut app = AppManifest {
            id: "a".into(),
            name: "../escape".into(),
            stack: Stack::StaticDir,
            ..Default::default()
        };
        assert!(app.validate().is_err());
        app.name = "safe".into();
        app.healthcheck_path = "//outside".into();
        assert!(app.validate().is_err());
    }
}
