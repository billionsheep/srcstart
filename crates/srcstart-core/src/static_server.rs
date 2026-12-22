use crate::AppManifest;
use anyhow::{Context, Result};
use percent_encoding::percent_decode_str;
use std::{
    fs::File,
    net::TcpListener,
    path::{Component, Path},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, Server};

pub(super) struct StaticServer {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl StaticServer {
    pub fn start(listener: TcpListener, app: &AppManifest) -> Result<Self> {
        let server =
            Server::from_listener(listener, None).map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        let root = app.root.canonicalize()?;
        let entry = app.entry.clone().context("missing static entry")?;
        let worker = thread::spawn(move || {
            while !halt.load(Ordering::Acquire) {
                match server.recv_timeout(Duration::from_millis(25)) {
                    Ok(Some(req)) => serve(req, &root, &entry),
                    Ok(None) => continue,
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(request: Request, root: &Path, entry: &Path) {
    if !matches!(request.method(), Method::Get | Method::Head) {
        let _ = request.respond(Response::empty(405));
        return;
    }
    let resource = request
        .url()
        .split('?')
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    let decoded = percent_decode_str(resource).decode_utf8_lossy();
    let path = if decoded.is_empty() {
        entry
    } else {
        Path::new(decoded.as_ref())
    };
    let file = path
        .components()
        .all(|c| matches!(c,Component::Normal(name) if !name.to_string_lossy().starts_with('.')))
        .then(|| root.join(path))
        .and_then(|mut p| {
            if p.is_dir() {
                p.push("index.html");
            }
            p.canonicalize().ok()
        })
        .filter(|p| p.starts_with(root) && p.is_file());
    if let Some(path) = file
        && let Ok(f) = File::open(&path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let response = Response::from_file(f)
            .with_header(Header::from_bytes("Content-Type", mime.as_ref()).unwrap())
            .with_header(Header::from_bytes("Cache-Control", "no-cache").unwrap());
        let _ = request.respond(response);
    } else {
        let _ = request.respond(Response::empty(404));
    }
}
