//! Studio owns only its library window. Launched apps own their own lifetimes.
use crate::{
    build_webview,
    smoke::{self, Probe},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use srcstart_core::{Paths, bundle, doctor, recipe, source, supervisor};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
    window::WindowBuilder,
};
use wry::{DragDropEvent, NewWindowResponse, WebView, WebViewBuilder};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    kind: String,
    #[serde(default)]
    value: String,
}

enum Signal {
    Action(Action),
    Finished(Result<String>),
    Hover(bool),
}

fn library(paths: &Paths) -> Result<Value> {
    let items:Vec<_>=bundle::list(paths)?.into_iter().map(|a| {
        json!({"id":a.id,"name":a.name,"stack":a.stack,"running":supervisor::state(paths,&a.id).is_ok()})
    }).collect();
    Ok(json!(items))
}

fn perform(paths: &Paths, msg: Action) -> Result<String> {
    let id = &msg.value;
    match msg.kind.as_str() {
        "install" => {
            let (app, _) = source::install(paths, id)?;
            Ok(format!("Installed {}", app.name))
        }
        "open" => {
            let app = bundle::lookup(paths, id)?;
            ensure!(
                supervisor::state(paths, id).is_err(),
                "{} is already running",
                app.name
            );
            let mut cmd = Command::new(bundle::executable(paths, &app));
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Some(base) = env::var_os("SRCSTART_SMOKE_DIR") {
                cmd.env(
                    "SRCSTART_SMOKE_DIR",
                    PathBuf::from(base).join(format!("guest-{id}")),
                );
            }
            let mut child = cmd.spawn()?;
            thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(format!("Opening {}", app.name))
        }
        "stop" => {
            supervisor::request_stop(paths, id)?;
            Ok(format!("Stopped {id}"))
        }
        "logs" => {
            let log = supervisor::log_path(paths, id)?;
            ensure!(log.is_file(), "No log yet. Open the app first.");
            open::that_detached(log)?;
            Ok("Opened log".into())
        }
        "data" => {
            bundle::lookup(paths, id)?;
            let data = paths.home.join("data").join(id);
            fs::create_dir_all(&data)?;
            open::that_detached(data)?;
            Ok("Opened data folder".into())
        }
        "uninstall" => {
            source::uninstall(paths, id, false)?;
            Ok(format!("Uninstalled {id}"))
        }
        _ => bail!("unknown Studio action"),
    }
}

fn call(web: &WebView, method: &str, args: Value) -> Result<()> {
    web.evaluate_script(&format!("window.studio.{method}({args})"))?;
    Ok(())
}

pub fn run(paths: Paths) -> Result<()> {
    let start = Instant::now();
    let mut probe = Probe::new(
        start,
        env::var_os("SRCSTART_SMOKE_DIR").map(PathBuf::from),
        None,
    )?;
    let mut events = EventLoopBuilder::<Signal>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("SrcStart Studio")
        .with_inner_size(LogicalSize::new(1100, 760))
        .with_min_inner_size(LogicalSize::new(720, 510))
        .build(&events)?;
    let proxy = events.create_proxy();
    #[cfg(target_os = "macos")]
    let _menu = {
        let sender = proxy.clone();
        crate::mac::menu("SrcStart", move |act| {
            let _ = sender.send_event(Signal::Action(Action {
                kind: act.to_owned(),
                value: String::new(),
            }));
        })?
    };
    #[cfg(target_os = "macos")]
    {
        let (number, visible) = crate::mac::info(&window);
        probe.mark("native", json!({"number":number,"visible":visible}));
    }
    supervisor::cleanup_stale(&paths)?;
    let sender = proxy.clone();
    let drag = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_html(include_str!("studio.html"))
        .with_incognito(true)
        .with_navigation_handler(|url| url == "about:blank" || url.is_empty())
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            if let Ok(action) = serde_json::from_str(request.body()) {
                let _ = sender.send_event(Signal::Action(action));
            }
        })
        .with_drag_drop_handler(move |event| {
            match event {
                DragDropEvent::Enter { .. } => {
                    let _ = drag.send_event(Signal::Hover(true));
                }
                DragDropEvent::Leave => {
                    let _ = drag.send_event(Signal::Hover(false));
                }
                DragDropEvent::Drop { paths, .. } => {
                    let _ = drag.send_event(Signal::Hover(false));
                    if let Some(path) = paths.first().and_then(|p| p.to_str()) {
                        let _ = drag.send_event(Signal::Action(Action {
                            kind: "install".into(),
                            value: path.into(),
                        }));
                    }
                }
                _ => {}
            }
            true
        });
    let builder = if probe.active() {
        builder.with_initialization_script(smoke::ERRORS)
    } else {
        builder
    };
    let web = build_webview(builder, &window)?;
    let mut last = Value::Null;
    let mut loaded = false;
    let mut busy = false;
    let mut next = Instant::now();
    let mut refresh = Instant::now();
    let mut error = None;
    let code = events.run_return(|event, _, flow| {
        if matches!(*flow, ControlFlow::ExitWithCode(_)) {
            return;
        }
        *flow = ControlFlow::WaitUntil(next);
        let handle = || -> Result<()> {
            let action = match event {
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                }
                | Event::LoopDestroyed => {
                    if busy {
                        let msg = "Wait for the current operation to finish.";
                        call(&web, "notice", json!({"error":msg}))?;
                    } else {
                        probe.mark("closing", json!(null));
                        probe.mark("reaped", json!(null));
                        *flow = ControlFlow::Exit;
                    }
                    return Ok(());
                }
                Event::UserEvent(Signal::Hover(on)) => return call(&web, "hover", json!(on)),
                Event::UserEvent(Signal::Finished(result)) => {
                    busy = false;
                    let info = match result {
                        Ok(message) => json!({"message":message}),
                        Err(e) => json!({"error":format!("{e:#}")}),
                    };
                    call(&web, "notice", info)?;
                    refresh = Instant::now();
                    return Ok(());
                }
                Event::UserEvent(Signal::Action(a)) => a,
                Event::MainEventsCleared if Instant::now() >= next => {
                    next = Instant::now()
                        + Duration::from_millis(if probe.active() { 35 } else { 600 });
                    *flow = ControlFlow::WaitUntil(next);
                    if loaded && !busy && Instant::now() >= refresh {
                        refresh = Instant::now() + Duration::from_millis(600);
                        let snapshot = library(&paths)?;
                        if last != snapshot {
                            call(&web, "library", snapshot.clone())?;
                            last = snapshot;
                        }
                    }
                    let Some(kind) = probe.action(&web) else {
                        return Ok(());
                    };
                    Action {
                        kind,
                        value: String::new(),
                    }
                }
                _ => return Ok(()),
            };
            let mut action = action;
            match action.kind.as_str() {
                "ready" => {
                    loaded = true;
                    last = library(&paths)?;
                    let data = json!({
                        "apps":last,
                        "recipes":recipe::all()?,
                        "picker":cfg!(target_os="macos")
                    });
                    call(&web, "init", data)?;
                    probe.mark("studio", json!(null));
                    return Ok(());
                }
                "close" | "quit" => {
                    #[cfg(target_os = "macos")]
                    crate::mac::close(&window);
                    #[cfg(not(target_os = "macos"))]
                    if !busy {
                        *flow = ControlFlow::Exit;
                    }
                    return Ok(());
                }
                "reload" if !busy => {
                    web.load_html(include_str!("studio.html"))?;
                    return Ok(());
                }
                "doctor" => return call(&web, "checks", json!(doctor::checks(&paths))),
                #[cfg(target_os = "macos")]
                "browse" if !busy => {
                    let Some(value) = crate::mac::choose_project() else {
                        return Ok(());
                    };
                    action = Action {
                        kind: "install".into(),
                        value,
                    };
                }
                _ => {}
            }
            if busy {
                return Ok(());
            }
            busy = true;
            call(&web, "busy", json!(action.kind))?;
            let sender = proxy.clone();
            let paths = paths.clone();
            thread::spawn(move || {
                let _ = sender.send_event(Signal::Finished(perform(&paths, action)));
            });
            Ok(())
        };
        if let Err(e) = handle()
            && (!loaded || call(&web, "notice", json!({"error":format!("{e:#}")})).is_err())
        {
            error = Some(e);
            *flow = ControlFlow::Exit;
        }
    });
    if let Some(e) = error {
        return Err(e);
    }
    (code == 0)
        .then_some(())
        .context("Studio event loop failed")
}
