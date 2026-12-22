//! AppKit integration kept on the event-loop thread.
use anyhow::{Context, Result};
use block2::RcBlock;
use muda::{
    Menu, MenuEvent, MenuItem, PredefinedMenuItem as Native, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};
use objc2::{AllocAnyThread, MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSFont, NSImage, NSImageView,
    NSTextField, NSWindow,
};
use objc2_foundation::{NSDictionary, NSError, NSPoint, NSRect, NSSize, NSString};
use std::{fs, path::PathBuf, sync::Arc};
use tao::{platform::macos::WindowExtMacOS, window::Window};
use wry::{WebView, WebViewExtMacOS};

fn native(window: &Window) -> &NSWindow {
    // SAFETY: tao owns this NSWindow for the borrowed lifetime. All callers run
    // on the AppKit thread, including the smoke-test close path.
    unsafe { &*window.ns_window().cast::<NSWindow>() }
}

pub fn close(window: &Window) {
    native(window).performClose(None);
}

pub fn info(window: &Window) -> (isize, bool) {
    let win = native(window);
    (win.windowNumber(), win.isVisible())
}

/// Native first frame while WebKit starts its content process.
pub struct FirstFrame {
    labels: Vec<Retained<NSTextField>>,
    icon: Option<Retained<NSImageView>>,
}

impl FirstFrame {
    pub fn show(window: &Window, name: &str) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("AppKit requires main thread")?;
        let win = native(window);
        let view = win.contentView().context("missing content view")?;
        let size = view.bounds().size;
        win.center();
        win.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        let icon = NSApplication::sharedApplication(mtm)
            .applicationIconImage()
            .map(|image| {
                let image = NSImageView::imageViewWithImage(&image, mtm);
                image.setFrame(NSRect::new(
                    NSPoint::new(size.width * 0.5 - 42., size.height * 0.5 + 8.),
                    NSSize::new(84., 84.),
                ));
                view.addSubview(&image);
                image
            });
        let mut labels = Vec::new();
        for (value, points, offset) in [(name, 27., -40.), ("Opening workspace", 14., -67.)] {
            let label = NSTextField::labelWithString(&NSString::from_str(value), mtm);
            label.setFont(Some(&NSFont::systemFontOfSize(points)));
            if points < 20. {
                label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            }
            label.sizeToFit();
            label.setFrameOrigin(NSPoint::new(
                (size.width - label.frame().size.width) * 0.5,
                size.height * 0.5 + offset,
            ));
            view.addSubview(&label);
            labels.push(label);
        }
        win.makeKeyAndOrderFront(None);
        win.display();
        objc2_quartz_core::CATransaction::flush();
        Ok(Self { labels, icon })
    }

    // Wry replaces the content view. Keep the labels above the WKWebView until
    // its first animation frame so there is no flash of white between surfaces.
    pub fn attach(&self, window: &Window) {
        if let Some(view) = native(window).contentView() {
            for label in &self.labels {
                view.addSubview(label);
            }
            if let Some(icon) = &self.icon {
                view.addSubview(icon);
            }
        }
    }
}

impl Drop for FirstFrame {
    fn drop(&mut self) {
        for label in &self.labels {
            label.removeFromSuperview();
        }
        if let Some(icon) = &self.icon {
            icon.removeFromSuperview();
        }
    }
}

pub fn menu(name: &str, callback: impl Fn(&str) + Send + Sync + 'static) -> Result<Menu> {
    let item = |id: &'static str, label: &str, code| {
        MenuItem::with_id(
            id,
            label,
            true,
            Some(Accelerator::new(Modifiers::META, code)),
        )
    };
    let app = Submenu::with_items(
        name,
        true,
        &[
            &Native::hide(None),
            &Native::hide_others(None),
            &Native::separator(),
            &item("quit", &format!("Quit {name}"), Code::KeyQ),
        ],
    )?;
    let file = Submenu::with_items("File", true, &[&item("close", "Close Window", Code::KeyW)])?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &Native::undo(None),
            &Native::redo(None),
            &Native::separator(),
            &Native::cut(None),
            &Native::copy(None),
            &Native::paste(None),
            &Native::select_all(None),
        ],
    )?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item("reload", "Reload", Code::KeyR),
            &Native::minimize(None),
            &Native::fullscreen(None),
        ],
    )?;
    let menu = Menu::with_items(&[&app, &file, &edit, &view])?;
    MenuEvent::set_event_handler(Some(Arc::new(move |event| callback(event.id.as_ref()))));
    menu.init_for_nsapp();
    Ok(menu)
}

/// Capture actual WebKit pixels without requesting access to other windows.
pub fn snapshot(web: &WebView, target: PathBuf) {
    let capture = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
        let save = || -> Result<()> {
            // SAFETY: WebKit retains the callback image during the invocation.
            let image = unsafe { image.as_ref() }.context("WKWebView snapshot failed")?;
            let tiff = image.TIFFRepresentation().context("missing pixels")?;
            let bitmap = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)
                .context("decode pixels")?;
            // SAFETY: PNG accepts an empty typed properties dictionary.
            let data = unsafe {
                bitmap.representationUsingType_properties(
                    NSBitmapImageFileType::PNG,
                    &NSDictionary::new(),
                )
            }
            .context("PNG encoding failed")?;
            let temp = target.with_extension("partial");
            fs::write(&temp, data.to_vec())?;
            fs::rename(temp, &target)?;
            Ok(())
        };
        if let Err(e) = save() {
            eprintln!("Capture failed: {e:#}");
        }
    });
    // SAFETY: called on main thread. WebKit copies the completion block.
    unsafe {
        web.webview()
            .takeSnapshotWithConfiguration_completionHandler(None, &capture);
    }
}

/// Dispatch through the installed AppKit menu, without global key events.
pub fn menu_action(key: &str, perform: bool) -> bool {
    use objc2_app_kit::NSEventModifierFlags;
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(bar) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return false;
    };
    for item in bar.itemArray().iter() {
        let Some(submenu) = item.submenu() else {
            continue;
        };
        for (index, entry) in submenu.itemArray().iter().enumerate() {
            if entry.keyEquivalent().to_string() == key
                && entry
                    .keyEquivalentModifierMask()
                    .contains(NSEventModifierFlags::Command)
            {
                if perform {
                    submenu.performActionForItemAtIndex(index as isize);
                }
                return true;
            }
        }
    }
    false
}

pub fn choose_project() -> Option<String> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    let panel = NSOpenPanel::openPanel(MainThreadMarker::new()?);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(true);
    panel.setAllowsMultipleSelection(false);
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    Some(panel.URL()?.path()?.to_string())
}

/// WKWebsiteDataStore operations are asynchronous and must run in this app's
/// bundle context. Pump the main run loop until WebKit confirms removal.
pub fn remove_store(id: [u8; 16]) -> Result<()> {
    use anyhow::ensure;
    use objc2_foundation::{NSDate, NSRunLoop};
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    use wry::WebViewExtDarwin;

    fn wait<T>(rx: mpsc::Receiver<T>) -> Result<T> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let main = NSRunLoop::currentRunLoop();
        loop {
            if let Ok(reply) = rx.try_recv() {
                return Ok(reply);
            }
            ensure!(
                Instant::now() < deadline,
                "timed out waiting for WebKit website data"
            );
            main.runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.015));
        }
    }
    fn stores() -> Result<Vec<[u8; 16]>> {
        let (tx, rx) = mpsc::channel();
        WebView::fetch_data_store_identifiers(move |ids| {
            let _ = tx.send(ids);
        })?;
        wait(rx)
    }
    ensure!(
        objc2::available!(macos = 14.0),
        "custom data stores require macOS 14 or later"
    );
    let mtm = MainThreadMarker::new().context("missing main thread")?;
    let _app = NSApplication::sharedApplication(mtm);
    // Initialize WebKit's main run loop before asking its storage worker to
    // dispatch a callback. No WebView has been created in this helper.
    // SAFETY: this main-thread-only constructor creates an in-memory store.
    let _bootstrap = unsafe { objc2_web_kit::WKWebsiteDataStore::nonPersistentDataStore(mtm) };
    if stores()?.contains(&id) {
        let (tx, rx) = mpsc::channel();
        WebView::remove_data_store(&id, move |result| {
            let _ = tx.send(result);
        });
        wait(rx)??;
        ensure!(
            !stores()?.contains(&id),
            "WebKit retained this app's profile"
        );
    }
    Ok(())
}
