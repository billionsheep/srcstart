//! One exclusive lease per app, including setup commands. Dropping the lease
//! closes the static listener or terminates the complete backend process group.
mod log;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

use crate::{
    AppManifest, Paths, Stack, manifest::validate_id, port, runtime, static_server::StaticServer,
};
use anyhow::{Context, Result, bail, ensure};
use log::{Log, Progress, capture};
pub use log::{log_path, tail};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{self, Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Dispatch the prebuilt executable's internal pipe guardian before parsing CLI flags.
pub fn dispatch_guard() -> Result<bool> {
    #[cfg(unix)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--srcstart-watch")
    {
        platform::watch()?;
        return Ok(true);
    }
    Ok(false)
}

#[derive(Serialize, Deserialize, Debug)]
pub struct State {
    pub pid: u32,
    pub owner_pid: u32,
    pub pgid: u32,
    pub port: u16,
    pub started_at: u128,
    identity: Option<String>,
}

fn file(paths: &Paths, id: &str, ext: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(paths.home.join("run").join(format!("{id}.{ext}")))
}

pub fn state(paths: &Paths, id: &str) -> Result<State> {
    Ok(serde_json::from_slice(&fs::read(file(
        paths, id, "json",
    )?)?)?)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

struct Lease {
    lock: File,
    record: PathBuf,
    stop: PathBuf,
}

impl Lease {
    fn acquire(paths: &Paths, id: &str) -> Result<Self> {
        fs::create_dir_all(paths.home.join("run"))?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(file(paths, id, "lock")?)?;
        lock.try_lock()
            .with_context(|| format!("{id} is already running"))?;
        let record = file(paths, id, "json")?;
        if let Ok(old) = state(paths, id) {
            platform::recover(&old)?;
        }
        remove(&record)?;
        let stop = file(paths, id, "stop")?;
        remove(&stop)?;
        Ok(Self { lock, record, stop })
    }

    fn publish(&self, pid: u32, port: u16, background: bool) -> Result<()> {
        let state = State {
            pid,
            owner_pid: process::id(),
            pgid: if background { pid } else { 0 },
            port,
            started_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
            identity: if background {
                platform::identity(pid)
            } else {
                None
            },
        };
        let mut tmp = tempfile::NamedTempFile::new_in(self.record.parent().unwrap())?;
        serde_json::to_writer(&mut tmp, &state)?;
        tmp.persist(&self.record)?;
        Ok(())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let _ = remove(&self.record);
        let _ = remove(&self.stop);
        // Only the exclusive owner unlinks the lock, after all state is gone.
        let _ = remove(&self.record.with_extension("lock"));
        let _ = self.lock.unlock();
    }
}

pub fn cleanup_stale(paths: &Paths) -> Result<()> {
    let run = paths.home.join("run");
    if !run.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&run)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json")
            && let Some(id) = path.file_stem().and_then(|s| s.to_str())
        {
            // A live owner holds the exclusive file lock.
            if let Ok(lease) = Lease::acquire(paths, id) {
                drop(lease);
            }
        }
    }
    Ok(())
}

pub fn request_stop(paths: &Paths, id: &str) -> Result<()> {
    let record = file(paths, id, "json")?;
    ensure!(record.exists(), "{id} is not running");
    if let Ok(lease) = Lease::acquire(paths, id) {
        drop(lease);
        return Ok(());
    }
    fs::write(file(paths, id, "stop")?, b"stop")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while record.exists() {
        ensure!(Instant::now() < deadline, "stop timed out for {id}");
        thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

struct Backend {
    child: Child,
    group: platform::Group,
    readers: Vec<JoinHandle<()>>,
}

impl Backend {
    fn spawn(mut cmd: Command, log: Arc<Mutex<Log>>, progress: Progress) -> Result<Self> {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (mut child, group) = platform::Group::spawn(&mut cmd).with_context(|| {
            format!(
                "could not launch {}. Check the runtime in Auto-Doctor",
                cmd.get_program().to_string_lossy()
            )
        })?;
        let readers = vec![
            capture(child.stdout.take().unwrap(), log.clone(), progress.clone()),
            capture(child.stderr.take().unwrap(), log, progress),
        ];
        Ok(Self {
            child,
            group,
            readers,
        })
    }

    fn shutdown(&mut self) -> Result<()> {
        if self.readers.is_empty() {
            return Ok(());
        }
        self.group.terminate(Some(&mut self.child))?;
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        Ok(())
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

pub struct Supervisor {
    backend: Option<Backend>,
    server: Option<StaticServer>,
    lease: Option<Lease>,
    cancel: Arc<AtomicBool>,
    pub port: u16,
    pub url: String,
}

impl Supervisor {
    pub fn start(
        paths: &Paths,
        app: &AppManifest,
        cancel: Arc<AtomicBool>,
        progress: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<Self> {
        app.validate()?;
        ensure!(
            app.root.is_dir(),
            "Missing project directory {}",
            app.root.display()
        );
        cleanup_stale(paths)?;
        let lease = Lease::acquire(paths, &app.id)?;
        let progress: Progress = Arc::new(progress);
        let listener = port::reserve(&app.id)?;
        let port = listener.local_addr()?.port();
        let url = format!("http://127.0.0.1:{port}{}", app.healthcheck_path);
        let log_file = log_path(paths, &app.id)?;
        fs::create_dir_all(log_file.parent().unwrap())?;
        let marker = paths.home.join("data").join(&app.id).join(".ready");
        let seconds = app
            .timeout_secs
            .unwrap_or(if marker.exists() { 20 } else { 60 });
        let deadline = Instant::now() + Duration::from_secs(seconds);
        let log = Log::open(&log_file)?;
        log.lock()
            .unwrap()
            .write(format!("\n--- Starting {} on {port} ---\n", app.name).as_bytes())?;
        let mut service = Self {
            backend: None,
            server: None,
            lease: Some(lease),
            cancel,
            port,
            url,
        };
        let result = (|| -> Result<()> {
            let lease = service.lease.as_ref().unwrap();
            if app.stack == Stack::StaticDir {
                progress("Opening local files");
                service.server = Some(StaticServer::start(listener, app)?);
                lease.publish(process::id(), port, false)?;
            } else {
                let cmd = runtime::prepare(paths, app, port, |stage, cmd| {
                    service.check_boot(deadline)?;
                    progress(stage);
                    let mut setup = Backend::spawn(cmd, log.clone(), progress.clone())?;
                    lease.publish(setup.child.id(), port, true)?;
                    loop {
                        service.check_boot(deadline)?;
                        if let Some(status) = setup.child.try_wait()? {
                            setup.shutdown()?;
                            ensure!(status.success(), "{stage} failed ({status})");
                            break;
                        }
                        thread::sleep(Duration::from_millis(25));
                    }
                    Ok(())
                })?;
                service.check_boot(deadline)?;
                progress("Starting the local server");
                drop(listener);
                let backend = Backend::spawn(cmd, log.clone(), progress.clone())?;
                lease.publish(backend.child.id(), port, true)?;
                service.backend = Some(backend);
            }
            progress("Waiting for HTTP");
            loop {
                service.check_boot(deadline)?;
                if let Some(proc) = &mut service.backend
                    && let Some(status) = proc.child.try_wait()?
                {
                    bail!("Server exited before it was ready ({status})");
                }
                if healthy(port, &app.healthcheck_path) {
                    break;
                }
                thread::sleep(Duration::from_millis(80));
            }
            // Launchers such as /usr/bin/python3 may exec the real interpreter
            // between spawn and bind. Refresh its signature after HTTP readiness.
            if let Some(proc) = &service.backend {
                lease.publish(proc.child.id(), port, true)?;
            }
            fs::create_dir_all(marker.parent().unwrap())?;
            fs::write(&marker, b"")?;
            progress("Ready");
            Ok(())
        })();
        if let Err(err) = result {
            service.shutdown()?;
            let text = tail(&log_file).unwrap_or_default();
            let latest = text
                .rsplit_once(" ---\n")
                .map_or(text.as_str(), |(_, lines)| lines);
            bail!("{err:#}\n{latest}");
        }
        Ok(service)
    }

    fn check_boot(&self, deadline: Instant) -> Result<()> {
        ensure!(!self.stopping(), "Launch cancelled");
        ensure!(
            Instant::now() < deadline,
            "Timed out waiting for {}",
            self.url
        );
        Ok(())
    }

    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Acquire) || self.lease.as_ref().is_none_or(|l| l.stop.exists())
    }

    pub fn check_running(&mut self) -> Result<()> {
        if let Some(proc) = &mut self.backend
            && let Some(status) = proc.child.try_wait()?
        {
            bail!("Server exited ({status})");
        }
        Ok(())
    }

    pub fn shutdown(&mut self) -> Result<()> {
        if let Some(mut proc) = self.backend.take() {
            proc.shutdown()?;
        }
        self.server.take();
        self.lease.take();
        Ok(())
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn healthy(port: u16, path: &str) -> bool {
    let timeout = Duration::from_millis(300);
    let check = || -> io::Result<bool> {
        let mut stream = TcpStream::connect_timeout(&(port::LOCAL, port).into(), timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )?;
        let mut status = String::new();
        BufReader::new(stream).take(1024).read_line(&mut status)?;
        Ok(status.starts_with("HTTP/")
            && status
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u16>().ok())
                .is_some_and(|v| (200..400).contains(&v)))
    };
    check().unwrap_or(false)
}
