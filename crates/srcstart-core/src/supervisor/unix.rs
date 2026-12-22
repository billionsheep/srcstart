use super::State;
use anyhow::{Result, ensure};
use std::{
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(super) struct Group(i32, Option<Child>);

// The OS closes this private pipe even after SIGKILL or an abort. A different
// process group observes EOF and takes over if the owner cannot run Drop.
pub(super) fn watch() -> Result<()> {
    let mut pipe = io::stdin().lock();
    let mut bytes = [0; 4];
    pipe.read_exact(&mut bytes)?;
    let pgid = i32::from_ne_bytes(bytes);
    ensure!(pgid > 1, "invalid process group");
    let mut done = [0; 1];
    if pipe.read_exact(&mut done).is_err() || done[0] != b'D' {
        Group(pgid, None).terminate(None)?;
    }
    Ok(())
}

impl Group {
    pub fn spawn(cmd: &mut Command) -> io::Result<(Child, Self)> {
        let mut watcher = Command::new(std::env::current_exe()?)
            .arg("--srcstart-watch")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut child = match cmd.process_group(0).spawn() {
            Ok(child) => child,
            Err(err) => {
                drop(watcher.stdin.take());
                let _ = watcher.wait();
                return Err(err);
            }
        };
        let pgid = child.id() as i32;
        if let Err(err) = watcher
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&pgid.to_ne_bytes())
        {
            let _ = Group(pgid, None).terminate(Some(&mut child));
            let _ = watcher.wait();
            return Err(err);
        }
        Ok((child, Self(pgid, Some(watcher))))
    }

    fn signal(&self, sig: i32) -> io::Result<()> {
        // Never pass 0 or -1 to kill, even with malformed crash metadata.
        if self.0 <= 1 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the negative ID addresses only the supervised process group.
        if unsafe { libc::kill(-self.0, sig) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn alive(&self) -> bool {
        !matches!(self.signal(0), Err(e) if e.raw_os_error() == Some(libc::ESRCH))
    }

    pub fn terminate(&mut self, mut child: Option<&mut Child>) -> Result<()> {
        for (sig, ms) in [(libc::SIGTERM, 1500), (libc::SIGKILL, 350)] {
            if let Err(err) = self.signal(sig)
                && err.raw_os_error() != Some(libc::ESRCH)
            {
                return Err(err.into());
            }
            let deadline = Instant::now() + Duration::from_millis(ms);
            loop {
                if let Some(proc) = child.as_mut() {
                    proc.try_wait()?;
                }
                if !self.alive() {
                    if let Some(mut watcher) = self.1.take() {
                        if let Some(mut pipe) = watcher.stdin.take() {
                            let _ = pipe.write_all(b"D");
                        }
                        ensure!(
                            watcher.wait()?.success(),
                            "process monitor exited unexpectedly"
                        );
                    }
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        ensure!(!self.alive(), "process group {} did not exit", self.0);
        Ok(())
    }
}

pub(super) fn identity(pid: u32) -> Option<String> {
    let out = Command::new("/bin/ps")
        .env("LC_ALL", "C")
        .args([
            "-ww",
            "-p",
            &pid.to_string(),
            "-o",
            "pgid=",
            "-o",
            "lstart=",
            "-o",
            "comm=",
        ])
        .output()
        .ok()?;
    let identity = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && identity.split_whitespace().next()?.parse::<u32>().ok()? == pid)
        .then_some(identity)
}

pub(super) fn recover(state: &State) -> Result<()> {
    if state.pid > 1
        && state.pid <= i32::MAX as u32
        && state.pgid == state.pid
        && let Some(expected) = &state.identity
        && identity(state.pid).as_ref() == Some(expected)
    {
        Group(state.pid as i32, None).terminate(None)?;
    }
    Ok(())
}
