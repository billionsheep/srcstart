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
        #[cfg(windows)]
        let apps = match env::var_os("SRCSTART_APPS_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => desktop()?,
        };
        #[cfg(target_os = "linux")]
        let apps = base.join(".local/share/applications");
        #[cfg(not(any(windows, target_os = "linux")))]
        let apps = base.join("Applications");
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

/// Honor Windows Known Folder redirection, including desktops moved to OneDrive.
#[cfg(windows)]
fn desktop() -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    // SAFETY: read the returned UTF-16 string before freeing the task allocation.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        let dir = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(dir.into())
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
