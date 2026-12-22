//! Read-only host diagnostics. Resolve tools on the caller's actual PATH.
use crate::{Paths, port::LOCAL};
use serde::Serialize;
use std::{env, net::TcpListener, path::PathBuf};

#[derive(Debug, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
    pub hint: &'static str,
}

fn executable(name: &str) -> Option<PathBuf> {
    let file = format!("{}{}", name, env::consts::EXE_SUFFIX);
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(&file))
        .find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.is_file()
                    && p.metadata()
                        .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(windows)]
            {
                p.is_file()
            }
        })
}

fn tool(name: &'static str, hint: &'static str) -> Check {
    let path = executable(name);
    Check {
        name,
        ok: path.is_some(),
        detail: path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found on PATH".into()),
        hint,
    }
}

fn webview() -> Check {
    #[cfg(unix)]
    let (ok, detail, hint) = {
        let (library, hint) = if cfg!(target_os = "macos") {
            (
                c"/System/Library/Frameworks/WebKit.framework/WebKit",
                "Check the macOS WebKit framework",
            )
        } else {
            (
                c"libwebkit2gtk-4.1.so.0",
                "Install the WebKitGTK 4.1 runtime",
            )
        };
        // SAFETY: the C string is static. No pointers escape the loaded framework.
        let ok = unsafe {
            let handle = libc::dlopen(library.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if !handle.is_null() {
                libc::dlclose(handle);
            }
            !handle.is_null()
        };
        (ok, library.to_string_lossy().into_owned(), hint)
    };
    #[cfg(windows)]
    let (ok, detail, hint) = {
        let found = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
            .iter()
            .filter_map(env::var_os)
            .map(PathBuf::from)
            .any(|path| {
                std::fs::read_dir(path.join("Microsoft/EdgeWebView/Application")).is_ok_and(
                    |entries| {
                        entries
                            .flatten()
                            .any(|d| d.path().join("msedgewebview2.exe").is_file())
                    },
                )
            });
        (
            found,
            "Microsoft Edge WebView2".into(),
            "Install Microsoft Edge WebView2 Runtime",
        )
    };
    Check {
        name: "webview",
        ok,
        detail,
        hint,
    }
}

pub fn checks(paths: &Paths) -> Vec<Check> {
    let mut checks = vec![
        tool(
            "uv",
            "Install uv and add it to PATH for managed Python projects",
        ),
        tool(
            "node",
            "Install Node.js and add it to PATH for Node projects",
        ),
        tool("git", "Install Git to clone repositories"),
    ];
    #[cfg(target_os = "macos")]
    checks.extend([
        tool("sips", "Check /usr/bin/sips"),
        tool("iconutil", "Check /usr/bin/iconutil"),
    ]);
    checks.push(webview());
    let listener = TcpListener::bind((LOCAL, 0));
    checks.push(Check {
        name: "loopback",
        ok: listener.is_ok(),
        detail: listener
            .and_then(|l| l.local_addr())
            .map(|a| a.to_string())
            .unwrap_or_else(|e| e.to_string()),
        hint: "Allow local TCP connections on 127.0.0.1",
    });
    let free = paths
        .home
        .ancestors()
        .find(|p| p.exists())
        .and_then(|p| fs2::available_space(p).ok());
    checks.push(Check {
        name: "disk",
        ok: free.is_some_and(|b| b >= 256 * 1024 * 1024),
        detail: free
            .map(|b| format!("{} MiB free", b / 1024 / 1024))
            .unwrap_or_else(|| "unknown".into()),
        hint: "Check storage and free at least 256 MiB on this volume",
    });
    checks
}
