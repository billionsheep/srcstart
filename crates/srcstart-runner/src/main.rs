#![cfg_attr(windows, windows_subsystem = "windows")]
mod boot;
mod diagnosis;
#[cfg(target_os = "macos")]
use srcstart_runner::mac;
use srcstart_runner::{build_webview, smoke};

use anyhow::{Context, Result, ensure};
use boot::Boot;
use serde_json::json;
use smoke::Probe;
use srcstart_core::{AppManifest, Paths, detect, doctor, supervisor};
use std::{
    env,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU16, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
    window::WindowBuilder,
};
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

enum Signal {
    Stage(String),
    Ready(String, u16),
    Failed(String),
    Action(String),
    Loaded(String),
}

fn resources() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    let parent = exe.parent().context("missing executable directory")?;
    Ok(if cfg!(target_os = "macos") {
        parent.join("../Resources")
    } else {
        parent.to_owned()
    })
}

fn options(start: Instant) -> Result<(Option<PathBuf>, Probe)> {
    let mut args = env::args_os().skip(1);
    let mut target = None;
    let mut dir = env::var_os("SRCSTART_SMOKE_DIR").map(PathBuf::from);
    let mut hold = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--target") => {
                target = Some(PathBuf::from(args.next().context("missing target")?))
            }
            Some("--smoke-dir") => {
                dir = Some(PathBuf::from(
                    args.next().context("missing smoke directory")?,
                ))
            }
            Some("--smoke-hold-ms") => {
                hold = Some(
                    args.next()
                        .context("missing duration")?
                        .to_string_lossy()
                        .parse()?,
                )
            }
            Some(a) if a.starts_with("-psn_") => {}
            _ => anyhow::bail!("unknown argument {arg:?}"),
        }
    }
    Ok((target, Probe::new(start, dir, hold)?))
}

fn load_app(target: Option<PathBuf>, resources: &Path) -> Result<AppManifest> {
    if let Some(target) = target {
        return detect::inspect(&target);
    }
    let mut app = AppManifest::read(&resources.join("app.toml"))?;
    app.validate()?;
    if app.root.is_relative() {
        app.root = resources.join(&app.root);
    }
    Ok(app)
}

fn external(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = open::that_detached(url);
    }
}

#[cfg(target_os = "macos")]
fn store_id(paths: &Paths, id: &str) -> [u8; 16] {
    use srcstart_core::port::fnv1a;
    let mut data = [0; 16];
    for (i, part) in data.chunks_mut(4).enumerate() {
        part.copy_from_slice(
            &fnv1a(format!("{i}/{}/{id}", paths.home.display()).as_bytes()).to_le_bytes(),
        );
    }
    data
}

fn main() -> Result<()> {
    let start = Instant::now();
    if supervisor::dispatch_guard()? {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--clear-web-store")
    {
        let id = match env::args().nth(2) {
            Some(id) => {
                srcstart_core::manifest::validate_id(&id)?;
                id
            }
            None => load_app(None, &resources()?)?.id,
        };
        return mac::remove_store(store_id(&Paths::discover()?, &id));
    }
    let (target, mut probe) = options(start)?;
    #[cfg(target_os = "macos")]
    let direct = target.is_some();
    let resources = resources()?;
    let app = load_app(target, &resources)?;
    let paths = Paths::discover()?;
    probe.mark("manifest", json!(app.id));
    let mut event_loop = EventLoopBuilder::<Signal>::with_user_event().build();
    #[cfg(target_os = "macos")]
    if probe.background() {
        mac::background(&mut event_loop);
    }
    let proxy = event_loop.create_proxy();
    probe.mark("loop", json!(null));
    let mut boot = Some(Boot::start(paths.clone(), app.clone(), proxy.clone()));
    let window = WindowBuilder::new()
        .with_title(&app.name)
        .with_inner_size(LogicalSize::new(app.window.width, app.window.height))
        .with_focused(!probe.background())
        .with_focusable(!probe.background())
        .with_visible(!cfg!(target_os = "macos"))
        .build(&event_loop)?;
    probe.mark("window", json!(null));
    #[cfg(target_os = "macos")]
    let mut first = Some(mac::FirstFrame::show(
        &window,
        &app.name,
        probe.background(),
    )?);
    #[cfg(target_os = "macos")]
    {
        let (number, visible) = mac::info(&window);
        probe.mark("native", json!({"number":number,"visible":visible}));
    }
    #[cfg(target_os = "macos")]
    let _menu = {
        let send = proxy.clone();
        mac::menu(&app.name, move |action| {
            let _ = send.send_event(Signal::Action(action.into()));
        })?
    };

    let html = diagnosis::html(&app.name, &resources);
    let allowed = Arc::new(AtomicU16::new(0));
    let port = allowed.clone();
    let ipc = proxy.clone();
    let load = proxy.clone();
    let mut context = WebContext::new(Some(paths.home.join("web").join(&app.id)));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_focused(!probe.background())
        .with_html(&html)
        .with_ipc_handler(move |request| {
            if matches!(
                request.body().as_str(),
                "paint" | "doctor" | "retry" | "logs" | "copy"
            ) {
                let _ = ipc.send_event(Signal::Action(request.into_body()));
            }
        })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = load.send_event(Signal::Loaded(url));
            }
        })
        .with_navigation_handler(move |url| {
            if url == "about:blank" || url.is_empty() {
                return true;
            }
            let current = port.load(Ordering::Acquire);
            if current != 0 && url.starts_with(&format!("http://127.0.0.1:{current}/")) {
                return true;
            }
            external(&url);
            false
        })
        .with_new_window_req_handler(|url, _| {
            external(&url);
            NewWindowResponse::Deny
        });
    let builder = if probe.active() {
        builder.with_initialization_script(smoke::ERRORS)
    } else {
        builder
    };
    #[cfg(target_os = "macos")]
    let builder = {
        use wry::WebViewBuilderExtDarwin;
        if probe.active() && env::var_os("SRCSTART_TEST_PERSIST").is_none() {
            builder.with_incognito(true)
        } else {
            builder.with_data_store_identifier(store_id(&paths, &app.id))
        }
    };
    let web = build_webview(builder, &window, &probe)?;
    #[cfg(target_os = "macos")]
    if (!probe.active() || env::var_os("SRCSTART_TEST_PERSIST").is_some())
        && objc2::available!(macos = 14.0)
    {
        let web_dir = paths.home.join("web").join(&app.id);
        std::fs::create_dir_all(&web_dir)?;
        let marker = if direct { "wk-direct" } else { "wk-store" };
        std::fs::write(web_dir.join(marker), store_id(&paths, &app.id))?;
    }
    #[cfg(target_os = "macos")]
    if let Some(first) = &first {
        first.attach(&window);
    }
    probe.mark("webview", json!(null));
    let mut painted = false;
    let mut stage = String::from("Opening workspace");
    let mut ready = None;
    let mut failure = None;
    let mut navigated = false;
    let mut displayed = false;
    let mut close_seen = false;
    let mut error = None;
    #[cfg(target_os = "macos")]
    let mut restore = probe.background();
    let mut next_poll = Instant::now();
    let exit = event_loop.run_return(|event, _, flow| {
        #[cfg(target_os = "macos")]
        if restore && matches!(event, Event::MainEventsCleared) {
            restore = false;
            mac::restore_background(&window);
        }
        if matches!(*flow, ControlFlow::ExitWithCode(_)) {
            return;
        }
        *flow = if probe.active() {
            ControlFlow::WaitUntil(next_poll)
        } else {
            ControlFlow::Wait
        };
        let action = match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::LoopDestroyed => {
                if !close_seen {
                    close_seen = true;
                    probe.mark("closing", json!(null));
                    boot.take();
                    probe.mark("reaped", json!(null));
                }
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(Signal::Action(act)) => Some(act),
            Event::UserEvent(Signal::Stage(s)) => {
                stage = s;
                if painted && !navigated {
                    let _ = web.evaluate_script(&format!("window.stage({})", json!(stage)));
                }
                None
            }
            Event::UserEvent(Signal::Ready(url, p)) => {
                allowed.store(p, Ordering::Release);
                probe.mark("healthy", json!(url));
                ready = Some(url);
                None
            }
            Event::UserEvent(Signal::Loaded(url)) => {
                probe.mark("loaded", json!(url));
                #[cfg(target_os = "macos")]
                if !painted && !navigated && probe.background() {
                    let sender = proxy.clone();
                    mac::first_snapshot(&web, move || {
                        let _ = sender.send_event(Signal::Action("snapshot".into()));
                    });
                }
                None
            }
            Event::UserEvent(Signal::Failed(msg)) => {
                failure = Some(msg);
                ready = None;
                displayed = false;
                if navigated {
                    navigated = false;
                    painted = false;
                    allowed.store(0, Ordering::Release);
                    let _ = web.load_html(&html);
                }
                None
            }
            Event::MainEventsCleared if probe.active() && Instant::now() >= next_poll => {
                next_poll = Instant::now() + Duration::from_millis(30);
                *flow = ControlFlow::WaitUntil(next_poll);
                probe.action(&web)
            }
            _ => return,
        };
        let mut handle = || -> Result<()> {
            match action.as_deref() {
                Some(frame @ ("paint" | "snapshot")) if !navigated && !painted => {
                    #[cfg(target_os = "macos")]
                    first.take();
                    painted = true;
                    probe.mark("splash", json!(frame));
                    #[cfg(target_os = "macos")]
                    if probe.active() {
                        let keys: Vec<_> = ["q", "r", "w", "c", "v", "a"]
                            .into_iter()
                            .filter(|key| mac::menu_action(key, false))
                            .collect();
                        probe.mark("menu", json!(keys));
                    }
                    web.evaluate_script(&format!("window.stage({})", json!(stage)))?;
                }
                Some("close" | "quit") => {
                    #[cfg(target_os = "macos")]
                    mac::close(&window);
                    #[cfg(not(target_os = "macos"))]
                    {
                        boot.take();
                        *flow = ControlFlow::Exit;
                    }
                }
                Some("reload") if navigated => web.reload()?,
                Some("retry") if displayed => {
                    boot.take();
                    failure = None;
                    displayed = false;
                    painted = false;
                    stage = "Retrying".into();
                    web.load_html(&html)?;
                    boot = Some(Boot::start(paths.clone(), app.clone(), proxy.clone()));
                }
                Some("copy") if displayed => {
                    if let Some(msg) = &failure
                        && let Ok(mut clipboard) = arboard::Clipboard::new()
                        && clipboard.set_text(msg).is_ok()
                    {
                        web.evaluate_script(
                            "document.getElementById('copy').textContent='Copied'",
                        )?;
                    }
                }
                Some("logs") if displayed => {
                    let _ = open::that_detached(supervisor::log_path(&paths, &app.id)?);
                }
                Some("doctor") if displayed => {
                    web.evaluate_script(&format!(
                        "window.showChecks({})",
                        json!(doctor::checks(&paths))
                    ))?;
                }
                _ => {}
            }
            if painted && !navigated {
                if let Some(ref url) = ready {
                    navigated = true;
                    web.load_url(url)?;
                } else if let Some(ref msg) = failure
                    && !displayed
                {
                    web.evaluate_script(&format!(
                        "window.problem({},{})",
                        json!(msg),
                        json!(diagnosis::hint(msg))
                    ))?;
                    displayed = true;
                    probe.mark("diagnosis", json!(diagnosis::hint(msg)));
                }
            }
            Ok(())
        };
        if let Err(e) = handle() {
            error = Some(e);
            *flow = ControlFlow::Exit;
        }
    });
    boot.take();
    if let Some(e) = error {
        return Err(e);
    }
    ensure!(exit == 0, "event loop exited with {exit}");
    Ok(())
}
