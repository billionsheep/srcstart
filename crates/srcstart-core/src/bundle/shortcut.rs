//! Use Shell Link COM directly. No shell, batch file or PowerShell startup.
use super::runner_name;
use anyhow::{Result, ensure};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::Path};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: scoped to the calling thread, balanced even for S_FALSE.
        unsafe { CoUninitialize() };
    }
}

fn with_link<T>(f: impl FnOnce(&IShellLinkW, &IPersistFile) -> Result<T>) -> Result<T> {
    // SAFETY: the link and both interfaces are dropped before leaving the apartment.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let _apartment = Apartment;
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    let file = link.cast()?;
    f(&link, &file)
}

pub(super) fn create(dir: &Path, dest: &Path) -> Result<()> {
    let shortcut = tempfile::Builder::new()
        .suffix(".lnk")
        .tempfile_in(dest.parent().unwrap())?
        .into_temp_path();
    // SAFETY: HSTRING keeps each NUL-terminated input alive through its call.
    with_link(|link, file| unsafe {
        link.SetPath(&HSTRING::from(dir.join(runner_name()).as_path()))?;
        link.SetWorkingDirectory(&HSTRING::from(dir))?;
        link.SetIconLocation(&HSTRING::from(dir.join("AppIcon.ico").as_path()), 0)?;
        file.Save(&HSTRING::from(&*shortcut), true)?;
        Ok(())
    })?;
    shortcut.persist_noclobber(dest)?;
    Ok(())
}

fn value(buf: &[u16]) -> OsString {
    OsString::from_wide(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

pub(super) fn verify(dir: &Path, dest: &Path) -> Result<()> {
    // Read the link without resolving or executing it. Explorer may rewrite its
    // tracking metadata, so compare the actual launch fields, not raw bytes.
    with_link(|link, file| unsafe {
        file.Load(&HSTRING::from(dest), STGM_READ)?;
        let mut buf = vec![0; 32768];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
        ensure!(
            Path::new(&value(&buf)) == dir.join(runner_name()),
            "launcher target changed"
        );
        link.GetWorkingDirectory(&mut buf)?;
        ensure!(Path::new(&value(&buf)) == dir, "launcher directory changed");
        let mut index = 0;
        link.GetIconLocation(&mut buf, &mut index)?;
        ensure!(
            index == 0 && Path::new(&value(&buf)) == dir.join("AppIcon.ico"),
            "launcher icon changed"
        );
        link.GetArguments(&mut buf)?;
        ensure!(buf[0] == 0, "launcher arguments changed");
        Ok(())
    })
}
