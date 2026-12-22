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
    collections::HashMap,
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime},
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

type Icons = HashMap<PathBuf, (SystemTime, String)>;

fn library(paths: &Paths, icons: &mut Icons) -> Result<Value> {
    let mut items = Vec::new();
    let mut refreshed = Icons::new();
    for app in bundle::list(paths)? {
        let path = bundle::icon_path(paths, &app);
        if let Ok(modified) = fs::metadata(&path).and_then(|m| m.modified()) {
            let cached = icons.remove(&path).filter(|(time, _)| *time == modified);
            if let Some(icon) =
                cached.or_else(|| crate::icon_data(&path).map(|data| (modified, data)))
            {
                refreshed.insert(path.clone(), icon);
            }
        }
        let origin = source::kind(paths, &app).ok();
        let state = supervisor::state(paths, &app.id).ok();
        items.push(json!({
            "id": app.id, "name": app.name, "stack": app.stack,
            "icon": refreshed.get(&path).map(|(_, data)| data),
            "running": state.is_some(), "port": state.as_ref().map(|s| s.port),
            "update": origin == Some(source::Kind::Git),
            "pack": cfg!(target_os = "macos") && origin == Some(source::Kind::Local)
        }));
    }
    *icons = refreshed;
    Ok(Value::Array(items))
}

fn reveal(path: &std::path::Path) -> Result<()> {
    ensure!(path.exists(), "launcher missing");
    #[cfg(target_os = "macos")]
    ensure!(
        Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .status()?
            .success(),
        "Finder could not show the app"
    );
    #[cfg(windows)]
    Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()
        .map(|mut child| {
            thread::spawn(move || {
                let _ = child.wait();
            });
        })?;
    #[cfg(target_os = "linux")]
    {
        let uri =
            url::Url::from_file_path(path).map_err(|_| anyhow::anyhow!("invalid desktop path"))?;
        let result = Command::new("dbus-send")
            .args([
                "--session",
                "--type=method_call",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .output();
        if !result.is_ok_and(|out| out.status.success()) {
            open::that_detached(path.parent().context("missing desktop directory")?)?;
        }
    }
    Ok(())
}

fn perform(paths: &Paths, msg: Action, output: Option<PathBuf>) -> Result<String> {
    let id = &msg.value;
    if let Some(output) = output {
        #[cfg(target_os = "macos")]
        {
            ensure!(msg.kind == "pack", "unexpected archive destination");
            srcstart_core::pack::installed(paths, id, &output)?;
            return Ok(format!("Exported {}", output.display()));
        }
        #[cfg(not(target_os = "macos"))]
        bail!("unsupported output {}", output.display());
    }
    match msg.kind.as_str() {
        "install" => {
            let (app, _) = source::install(paths, id)?;
            Ok(format!("Installed {}", app.name))
        }
        "reveal" => {
            let app = bundle::lookup(paths, id)?;
            reveal(&bundle::destination(paths, &app))?;
            Ok(format!("Located {}", app.name))
        }
        "update" => {
            let app = bundle::lookup(paths, id)?;
            ensure!(
                source::kind(paths, &app)? == source::Kind::Git,
                "Update requires a managed repository"
            );
            let updated = source::update(paths, id)?;
            Ok(format!("Updated {}", updated.name))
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
    #[cfg(target_os = "macos")]
    if probe.background() {
        crate::mac::background(&mut events);
    }
    let window = WindowBuilder::new()
        .with_visible(!probe.background())
        .with_focused(!probe.background())
        .with_focusable(!probe.background())
        .with_title("SrcStart Studio")
        .with_inner_size(LogicalSize::new(1100, 760))
        .with_min_inner_size(LogicalSize::new(720, 510))
        .build(&events)?;
    #[cfg(target_os = "macos")]
    if probe.background() {
        crate::mac::show_behind_desktop(&window);
    }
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
        .with_focused(!probe.background())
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
    let web = build_webview(builder, &window, &probe)?;
    let mut icons = Icons::new();
    let mut last = Value::Null;
    let mut loaded = false;
    let mut busy = false;
    #[cfg(target_os = "macos")]
    let mut restore = probe.background();
    let mut next = Instant::now();
    let mut refresh = Instant::now();
    let mut error = None;
    let code = events.run_return(|event, _, flow| {
        #[cfg(target_os = "macos")]
        if restore && matches!(event, Event::MainEventsCleared) {
            restore = false;
            crate::mac::restore_background(&window);
        }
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
                        let snapshot = library(&paths, &mut icons)?;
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
            let action = match action.kind.as_str() {
                "ready" => {
                    loaded = true;
                    last = library(&paths, &mut icons)?;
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
                    Action {
                        kind: "install".into(),
                        value,
                    }
                }
                _ => action,
            };
            if busy {
                return Ok(());
            }
            #[cfg(target_os = "macos")]
            let output = if action.kind == "pack" {
                let app = bundle::lookup(&paths, &action.value)?;
                ensure!(
                    source::kind(&paths, &app)? == source::Kind::Local,
                    "Pack requires a local project"
                );
                let Some(path) = probe
                    .archive(&app.id)
                    .or_else(|| crate::mac::choose_archive(&app.name))
                else {
                    return Ok(());
                };
                ensure!(
                    path.extension().is_some_and(|s| s == "zip"),
                    "Choose a .zip destination"
                );
                Some(path)
            } else {
                None
            };
            #[cfg(not(target_os = "macos"))]
            let output = None;
            busy = true;
            call(&web, "busy", json!(action.kind))?;
            let sender = proxy.clone();
            let paths = paths.clone();
            thread::spawn(move || {
                let _ = sender.send_event(Signal::Finished(perform(&paths, action, output)));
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
