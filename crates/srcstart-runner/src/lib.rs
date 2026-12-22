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

pub fn build_webview(builder: WebViewBuilder<'_>, window: &Window) -> Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        Ok(builder.build_gtk(window.default_vbox().context("missing GTK container")?)?)
    }
    #[cfg(not(target_os = "linux"))]
    Ok(builder.build(window)?)
}
