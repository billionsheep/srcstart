use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Paths {
    pub home: PathBuf,
    pub apps: PathBuf,
}

impl Paths {
    pub fn discover() -> Result<Self> {
        let base = env::home_dir().context("cannot locate user home")?;
        let apps = if cfg!(target_os = "linux") {
            base.join(".local/share/applications")
        } else if cfg!(windows) {
            base.join("Desktop")
        } else {
            base.join("Applications")
        };
        Self::resolve(&base, apps, |k| env::var_os(k).map(PathBuf::from))
    }

    fn resolve(base: &Path, apps: PathBuf, get: impl Fn(&str) -> Option<PathBuf>) -> Result<Self> {
        let home = get("SRCSTART_HOME").unwrap_or_else(|| base.join(".srcstart"));
        let apps = get("SRCSTART_APPS_DIR").unwrap_or(apps);
        ensure!(
            home.is_absolute() && apps.is_absolute(),
            "SrcStart paths must be absolute"
        );
        ensure!(
            home.parent().is_some() && apps.parent().is_some() && home != apps,
            "invalid SrcStart roots"
        );
        Ok(Self { home, apps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_independent() {
        let base = env::temp_dir();
        let roots = Paths::resolve(&base, base.join("default"), |k| Some(base.join(k))).unwrap();
        assert_eq!(roots.home, base.join("SRCSTART_HOME"));
        assert_eq!(roots.apps, base.join("SRCSTART_APPS_DIR"));
        let defaults = Paths::resolve(&base, base.join("default"), |_| None).unwrap();
        assert_eq!(defaults.home, base.join(".srcstart"));
        assert_eq!(defaults.apps, base.join("default"));
        assert!(Paths::resolve(&base, base.clone(), |_| Some("".into())).is_err());
    }
}
