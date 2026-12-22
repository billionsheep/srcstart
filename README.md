# SrcStart

[简体中文](README.zh-CN.md) · [Architecture](docs/ARCHITECTURE.md) · [Test evidence](docs/ROADMAP.md)

Open a local web project from a desktop icon. SrcStart starts the server, shows it in the system WebView and shuts down the managed process tree when you close the window. A static site runs inside the launcher. Each installed app can open independently of Studio.

## Try it

Build once from the repository root with Rust and Cargo. Keep `srcstart` and `srcstart-runner` in the same directory. Installing a project reuses the compiled runner.

```sh
cargo build --release --locked --workspace
./target/release/srcstart
```

In Studio, drop a folder or file, paste a GitHub repository URL, or install **Paper** from Recipes. Open Paper, type a note, close the window and reopen it. Try **CSV Lens** for a local Python chart or **JSON Tidy** for a PEP 723 formatter.

**Reveal** finds the installed launcher in your file manager. On macOS, drag it from Finder to the Dock. **Update** refreshes a managed Git checkout. **Pack** exports a local Mac project to a ZIP archive.

| System | Build and runtime | Installed project |
| --- | --- | --- |
| macOS | Xcode Command Line Tools and WKWebView | Ad-hoc signed `.app` in `~/Applications` |
| Windows | MSVC build tools and WebView2 | Desktop `.lnk` with an app icon and a private runner |
| Linux | GTK and WebKitGTK 4.1, including development packages when building | `.desktop` in `~/.local/share/applications` |

Use the [CI dependency list](.github/workflows/ci.yml) for Ubuntu. The [manual build](.github/workflows/release.yml) collects Mac disk images and archives, Windows executables and a per-user installer, and a Linux archive and AppImage. The AppImage uses the host’s WebKitGTK.

## Use the CLI

With the release directory on `PATH`, try these commands from the checkout.

```sh
srcstart doctor
srcstart inspect fixtures/py-http-tool
srcstart run fixtures/py-http-tool
srcstart install recipe:paper
srcstart list
# In Studio, open Paper, then close Paper and Studio.
srcstart studio
srcstart logs paper
srcstart uninstall paper --purge-data
```

To run a server in a terminal, use `srcstart serve fixtures/py-http-tool` and `srcstart stop py-http-tool` in another terminal. For a repository, use `srcstart install https://github.com/owner/repo` with a real owner and project, then `srcstart update <id>`. Updates and removal of managed checkouts stop if local changes are present.

- **Python** uses the system interpreter for plain scripts and `uv` for PEP 723 scripts and managed projects. Detection covers Streamlit, Gradio, FastAPI and Flask. An initialized project environment can restart offline without uv resolving packages again when the framework, `requirements.txt`, `pyproject.toml` and `uv.lock` are unchanged. Single-file PEP 723 scripts use uv’s separate script cache.
- **Node.js** projects can use a server script, Vite, Next.js, Astro or a package start or dev script. Install Node and the package manager selected by the lockfile. Projects with dependencies run from an isolated working copy.
- **Static sites** need an `index.html` or an HTML file. The preferred loopback port is derived from the app ID. If it is occupied, the app gets another port and the browser origin changes.

For a custom backend, place `srcstart.toml` at the project root. The command must serve HTTP on the assigned port. SrcStart passes `HOST` and `PORT` and expands `{PORT}` in arguments.

```toml
name = "Local dashboard"
command = ["node", "server.mjs", "--port", "{PORT}"]
healthcheck_path = "/"
```

## Data and portable apps

Local installs reference the original project directory. Keep it in place. Managed clones, environments, logs and app data live under `~/.srcstart`. Set absolute `SRCSTART_HOME` and `SRCSTART_APPS_DIR` paths to change the data and launcher directories. WebKit also manages per-app browser storage on macOS.

Close an app before removing it. `srcstart uninstall <id>` removes its launcher, registration, managed checkout and environment. Add `--purge-data` to clear its stored data, browser profile and logs. The original local project stays in place.

On macOS, `srcstart pack fixtures/py-http-tool -o Counter.zip` embeds the source and runner. The recipient still needs the project's runtimes. Review the archive before sharing. The signature is ad hoc. Run trusted code only, since project commands and dependency installers run with your account’s permissions.

## Measured on macOS

<!-- measured:start -->
2026-12-22 · macOS 27.3 · arm64 · release · [Raw measurements](docs/benchmarks/m5.5-macos-arm64.json)

| Measurement | Result |
| --- | ---: |
| `srcstart` with Studio | 5.010 MB |
| `srcstart-runner` | 2.377 MB |
| Idle runner RSS | 88.7 MiB |
| Entry to native splash draw | 188.0 ms |
| Entry to first HTML frame in WebKit | 562.2 ms |
| Static origin after restart | `http://127.0.0.1:43334/` |
| Signed install · `static-hello` | 99.2 ms |
| Signed install · `py-http-tool` | 97.4 ms |
| Signed install · `py-uv-pep723` | 95.5 ms |
| Signed install · `node-web-tool` | 97.8 ms |
| Close to runner exit · `py-http-tool` | 524.1 ms |
| Close to runner exit · `py-uv-pep723` | 491.8 ms |
| Close to runner exit · `node-web-tool` | 189.8 ms |

Test windows ran below the desktop without taking focus. Install times are medians of 3 local runs per fixture, including signing. Idle RSS is the median of 5 `ps` samples of the static app’s runner before screenshot capture. Separate WebKit processes are excluded. Each close was followed by process and listener checks.

```text
$ srcstart --version
srcstart 0.1.0
$ srcstart recipes
csv-lens	CSV Lens	builtin:csv-lens
paper	Paper	builtin:paper
json-tidy	JSON Tidy	builtin:json-tidy
uuid	UUID Desk	builtin:uuid
it-tools	IT Tools	https://github.com/CorentinTh/it-tools
drawio	draw.io	https://github.com/jgraph/drawio
markdown-it	Markdown Preview	https://github.com/markdown-it/markdown-it.github.io
mermaid	Mermaid Live Editor	https://github.com/mermaid-js/mermaid-live-editor
clippy	Clippy	https://github.com/bennettfeely/clippy
patterns	CSS Patterns	https://github.com/LeaVerou/css3patterns
```
<!-- measured:end -->

## Reproduce the checks

For local macOS checks that leave the desktop alone, run `scripts/verify-background.sh`. It checks formatting, Clippy, unit tests, signed bundles, real servers, port conflicts and process cleanup.

The complete `scripts/verify-m5.5.sh` gate checks native windows below the desktop and dispatches menu actions inside the test process. Run it in a macOS GUI session or a CI runner with Python, uv, Node.js, npm and Git. Each gate uses a new directory under `.srcstart-test-home`. The script checks both READMEs against the dated samples and writes fresh measurements to the test directory. Use `scripts/verify-m5.5.sh --record` on arm64 to refresh the published data.

Set `SRCSTART_VERIFY_FRAMEWORKS=1` for additional FastAPI, Flask and Vite windows backed by real registry downloads. The first gate run also downloads and checks the pinned actionlint archive if actionlint is missing.

## License

MIT
