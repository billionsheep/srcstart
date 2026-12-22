//! Shared native window integration for the standalone runner and CLI Studio.
#[cfg(target_os = "macos")]
pub mod mac;
pub mod smoke;
pub mod studio;
#[cfg(target_os = "linux")]
use anyhow::Context;
use anyhow::Result;
use tao::window::Window;
use wry::{WebView, WebViewBuilder};

pub fn build_webview(
    builder: WebViewBuilder<'_>,
    window: &Window,
    probe: &smoke::Probe,
) -> Result<WebView> {
    #[cfg(not(target_os = "macos"))]
    let _ = probe;
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        Ok(builder.build_gtk(window.default_vbox().context("missing GTK container")?)?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let web = builder.build(window)?;
        #[cfg(target_os = "macos")]
        if probe.background() && objc2::available!(macos = 14.0) {
            use wry::WebViewExtMacOS;
            // SAFETY: main thread, available since macOS 14. The acceptance
            // view must keep executing while below the desktop.
            unsafe {
                web.webview()
                    .configuration()
                    .preferences()
                    .setInactiveSchedulingPolicy(objc2_web_kit::WKInactiveSchedulingPolicy::None);
            }
        }
        Ok(web)
    }
}

pub fn icon_data(path: &std::path::Path) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let png = srcstart_core::icon::thumbnail(path)?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}
