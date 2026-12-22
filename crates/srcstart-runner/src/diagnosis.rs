use serde_json::json;
use std::path::Path;

pub fn hint(message: &str) -> &'static str {
    let text = message.to_lowercase();
    if text.contains("could not launch uv") {
        "Install uv to run this Python tool. Add uv to your PATH and choose Retry."
    } else if ["node", "npm", "pnpm", "bun", "yarn"]
        .iter()
        .any(|name| text.contains(&format!("could not launch {name}.")))
    {
        "Install Node.js and the project’s package manager. Run Auto-Doctor and retry."
    } else if text.contains("api key") || text.contains("api_key") {
        "Set the API key named in the traceback in your project environment, then retry."
    } else if text.contains("modulenotfounderror") || text.contains("cannot find module") {
        "Add the missing package to the project dependencies and retry."
    } else if text.contains("syntaxerror") || text.contains("syntax error") {
        "Correct the syntax at the file and line shown below, then retry."
    } else if text.contains("could not launch") || text.contains("not found") {
        "Run Auto-Doctor to check the required runtime and its location."
    } else if text.contains("timed out") {
        "Check the server’s port setting and healthcheck path in srcstart.toml."
    } else if text.contains("already running") {
        "Close the other window for this app, then retry."
    } else {
        "Read the last lines of the log for the cause. Run Auto-Doctor to check your setup."
    }
}

fn inline(text: &str) -> String {
    json!(text).to_string().replace('<', "\\u003c")
}

pub fn html(name: &str, resources: &Path) -> String {
    include_str!("launch.html")
        .replace(
            "__ICON__",
            &inline(
                &srcstart_runner::icon_data(&resources.join(if cfg!(windows) {
                    "AppIcon.ico"
                } else if cfg!(target_os = "macos") {
                    "AppIcon.icns"
                } else {
                    "AppIcon.png"
                }))
                .unwrap_or_default(),
            ),
        )
        .replace("__NAME__", &inline(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_distinguish_actionable_causes() {
        assert!(hint("ModuleNotFoundError: missing").contains("package"));
        assert!(hint("SyntaxError").contains("syntax"));
        assert!(hint("missing API_KEY").contains("key"));
        assert!(!html("</script><script>alert(1)", Path::new(".")).contains("</script><script>"));
    }
}
