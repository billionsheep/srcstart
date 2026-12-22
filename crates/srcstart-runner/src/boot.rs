use crate::Signal;
use srcstart_core::{
    AppManifest, Paths,
    supervisor::{self, Supervisor},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tao::event_loop::EventLoopProxy;

pub struct Boot {
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Boot {
    pub fn start(paths: Paths, app: AppManifest, proxy: EventLoopProxy<Signal>) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let worker = thread::spawn(move || {
            let report = proxy.clone();
            let running = Arc::new(AtomicBool::new(false));
            let ready = running.clone();
            let service = Supervisor::start(&paths, &app, stop.clone(), move |line| {
                if !running.load(Ordering::Relaxed) {
                    let _ = report.send_event(Signal::Stage(line.into()));
                }
            });
            match service {
                Ok(mut service) => {
                    ready.store(true, Ordering::Release);
                    let _ = proxy.send_event(Signal::Ready(service.url.clone(), service.port));
                    let mut error = None;
                    while !service.stopping() {
                        if let Err(e) = service.check_running() {
                            error = Some(e);
                            break;
                        }
                        thread::sleep(Duration::from_millis(35));
                    }
                    if let Err(e) = service.shutdown() {
                        error = Some(e);
                    }
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    let signal = if let Some(e) = error {
                        let lines = supervisor::log_path(&paths, &app.id)
                            .ok()
                            .and_then(|p| supervisor::tail(&p).ok())
                            .unwrap_or_default();
                        Signal::Failed(format!("{e:#}\n{lines}"))
                    } else {
                        Signal::Action("close".into())
                    };
                    let _ = proxy.send_event(signal);
                }
                Err(err) if !stop.load(Ordering::Acquire) => {
                    let _ = proxy.send_event(Signal::Failed(format!("{err:#}")));
                }
                _ => {}
            }
        });
        Self {
            cancel,
            worker: Some(worker),
        }
    }
}

impl Drop for Boot {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
