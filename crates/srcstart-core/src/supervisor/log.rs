use crate::{Paths, manifest::validate_id};
use anyhow::Result;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

const MAX_BYTES: u64 = 512 * 1024;
pub(super) type Progress = Arc<dyn Fn(&str) + Send + Sync>;

pub fn log_path(paths: &Paths, id: &str) -> Result<PathBuf> {
    validate_id(id)?;
    Ok(paths.home.join("logs").join(format!("{id}.log")))
}

pub fn tail(path: &Path) -> io::Result<String> {
    let mut source = File::open(path)?;
    let offset = source.metadata()?.len().saturating_sub(8192);
    source.seek(SeekFrom::Start(offset))?;
    let mut buf = Vec::new();
    source.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub(super) struct Log {
    path: PathBuf,
    writer: Option<File>,
    len: u64,
}

impl Log {
    pub fn open(path: &Path) -> io::Result<Arc<Mutex<Self>>> {
        let writer = OpenOptions::new().create(true).append(true).open(path)?;
        let len = writer.metadata()?.len();
        Ok(Arc::new(Mutex::new(Self {
            path: path.to_owned(),
            writer: Some(writer),
            len,
        })))
    }

    pub fn write(&mut self, buf: &[u8]) -> io::Result<()> {
        if self.len + buf.len() as u64 > MAX_BYTES {
            drop(self.writer.take());
            let previous = self.path.with_extension("log.1");
            if previous.exists() {
                fs::remove_file(&previous)?;
            }
            fs::rename(&self.path, previous)?;
            self.writer = Some(File::create(&self.path)?);
            self.len = 0;
        }
        self.writer
            .as_mut()
            .ok_or_else(|| io::Error::other("log unavailable"))?
            .write_all(buf)?;
        self.len += buf.len() as u64;
        Ok(())
    }
}

pub(super) fn capture(
    mut stream: impl Read + Send + 'static,
    log: Arc<Mutex<Log>>,
    progress: Progress,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(mut writer) = log.lock() {
                let _ = writer.write(&buf[..n]);
            }
            let text = String::from_utf8_lossy(&buf[..n]);
            if let Some(line) = text.lines().last() {
                progress(&line.chars().take(240).collect::<String>());
            }
        }
    })
}
