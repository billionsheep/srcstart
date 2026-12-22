//! Opt-in, local acceptance probes. Only fixed actions are accepted. No JS or
//! paths from a web page are ever passed to the native test interface.
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};
use wry::WebView;

pub struct Probe {
    start: Instant,
    dir: Option<PathBuf>,
    hold: Option<Duration>,
}

impl Probe {
    pub fn new(start: Instant, dir: Option<PathBuf>, hold: Option<u64>) -> Result<Self> {
        if let Some(path) = &dir {
            ensure!(path.is_absolute(), "smoke directory must be absolute");
            fs::create_dir_all(path)?;
        }
        Ok(Self {
            start,
            dir,
            hold: hold.map(Duration::from_millis),
        })
    }

    #[cfg(target_os = "macos")]
    pub fn archive(&self, id: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(format!("{id}.zip")))
    }

    pub fn background(&self) -> bool {
        cfg!(target_os = "macos") && self.dir.is_some()
    }

    pub fn active(&self) -> bool {
        self.dir.is_some() || self.hold.is_some()
    }

    pub fn mark(&self, event: &str, data: Value) {
        if let Some(dir) = &self.dir {
            let ms = self.start.elapsed().as_secs_f64() * 1000.;
            let record = json!({"event":event,"ms":ms,"data":data});
            if let Ok(mut f) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("trace.jsonl"))
            {
                let _ = writeln!(f, "{record}");
            }
        }
    }

    pub fn action(&mut self, web: &WebView) -> Option<String> {
        if self.hold.is_some_and(|t| self.start.elapsed() >= t) {
            self.hold = None;
            return Some("close".into());
        }
        let dir = self.dir.as_ref()?;
        let path = dir.join("action");
        let command = fs::read_to_string(&path).ok()?;
        fs::remove_file(path).ok()?;
        match command.trim() {
            #[cfg(target_os = "macos")]
            action @ ("cmd-w" | "cmd-q" | "cmd-r") => {
                let ok = crate::mac::menu_action(&action[4..], true);
                self.mark(action, json!(ok));
                None
            }
            "close" | "quit" | "reload" => Some(command.trim().into()),
            "retry" | "doctor" | "recipes" | "library" | "install-paper" | "open-paper"
            | "stop-paper" | "uninstall-paper" | "remove" | "cancel" | "update-journal"
            | "pack-solo" | "pack-py-http-tool" | "install-csv-lens" | "open-csv-lens"
            | "analyze" | "sample" | "format" | "compact" => {
                let _ = web.evaluate_script(&format!(
                    "document.getElementById({}).click()",
                    json!(command.trim())
                ));
                None
            }
            "edit-note" => {
                let _ = web.evaluate_script("(()=>{const n=document.querySelector('textarea');n.value='persisted by SrcStart';n.dispatchEvent(new Event('input',{bubbles:true}));})()");
                None
            }
            cmd if cmd.starts_with("capture ") => {
                let name = &cmd[8..];
                if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    let out = dir.join(format!("{name}.json"));
                    let _ = web.evaluate_script_with_callback(
                        r#"({
                        title:document.title, url:location.href, body:document.body.innerText,
                        width:innerWidth, height:innerHeight,
                        note:document.querySelector('textarea')?.value,
                        cards:[...document.querySelectorAll('#apps article')].map(card=>({
                            id:card.id,buttons:[...card.querySelectorAll('button')].map(b=>b.id),
                            image:card.querySelector('img')?.src,
                            pixels:card.querySelector('img')?.naturalWidth
                        })),
                        overflow:document.documentElement.scrollWidth>innerWidth ||
                          [...document.querySelectorAll('.tools')].some(t=>t.scrollWidth>t.clientWidth),
                        errors:window.__srcstartErrors || []
                    })"#,
                        move |s| {
                            let tmp = out.with_extension("tmp");
                            if fs::write(&tmp, s).is_ok() {
                                let _ = fs::rename(tmp, &out);
                            }
                        },
                    );
                    #[cfg(target_os = "macos")]
                    crate::mac::snapshot(web, dir.join(format!("{name}.png")));
                }
                None
            }
            _ => None,
        }
    }
}

pub const ERRORS: &str = r#"
window.__srcstartErrors=[];
const noteError=e=>window.__srcstartErrors.push(String(e));
addEventListener('error',e=>noteError(e.message||e.target.src),true);
addEventListener('unhandledrejection',e=>noteError(e.reason));
const original=console.error;
console.error=(...args)=>{noteError(args.join(' '));original.apply(console,args)};
"#;
