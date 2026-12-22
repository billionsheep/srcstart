# SrcStart

[简体中文](README.zh-CN.md) · **[Get a package](#packages)** · **[Build from source](#build-from-source)** · [Benchmarks](#measured-on-macos)

**Run local Python and Node.js tools from a desktop icon.** The server starts when you open the app and the managed process tree stops when you close it. No terminal needed.

![Studio installs CSV Lens, opens its native window, runs two local calculations and closes the Python server](docs/media/demo.gif)

**One take on macOS, 15 seconds.** CSV Lens groups the rows in Python. The recorder’s bottom strip shows the test action and live `ps` and `lsof` readings. On close, 3 processes and 1 listener dropped to 0. [Recording data](docs/media/demo.json) · [Python source](recipes/csv-lens/app.py)

## Get started

| Use a package | Build from source |
| --- | --- |
| In **Releases → Assets**, choose the [package for your system](#packages) if available. No Rust toolchain is needed to install projects. | From a checkout, run `cargo build --release --locked --workspace`, then [start Studio](#build-from-source). |

### Packages

| System | File to look for | Open Studio | What an installed project gets |
| --- | --- | --- | --- |
| macOS | `srcstart-macos-arm64.dmg` or `srcstart-macos-x86_64.dmg` | Copy `SrcStart.app` from the disk image and open it | An ad-hoc signed `.app` in `~/Applications` |
| Windows | `srcstart-windows-x86_64-setup.exe` | Run the per-user installer and open SrcStart from Start | A desktop `.lnk` with its own icon and runner |
| Linux | `srcstart-linux-x86_64.AppImage` | Make it executable and run it with GTK and WebKitGTK 4.1 installed | A `.desktop` entry in the application menu |

The [manual packaging workflow](.github/workflows/release.yml) produces build artifacts. If there are no release assets, use the source build below. For the CLI, keep `srcstart` beside `srcstart-runner` when extracting a Mac or Linux archive or downloading the Windows executables.

### Build from source

Install Rust and the build tools for your platform. Use Xcode Command Line Tools on macOS, MSVC and WebView2 on Windows, or the [GTK and WebKit development packages](.github/workflows/ci.yml) on Linux.

```sh
cargo build --release --locked --workspace
./target/release/srcstart
```

On Windows, start `target\release\srcstart.exe`. On macOS, `./target/release/srcstart studio --bundle ./SrcStart.app` also builds a Finder-ready manager from the existing binaries.

### Try a local Python app

- With Python installed, open **Recipes → CSV Lens → Install**. The recipe ships with Studio and uses the Python standard library.
- Choose **Open**, then **Analyze CSV**. Switch samples and run it again. Close the CSV Lens window and watch Studio return to **Stopped**.
- Choose **Reveal** to locate the launcher. On macOS you can drag the app from Finder into the Dock. It opens independently even after you quit Studio.

For your own project, drop a folder or script into Studio or paste a GitHub repository URL. **Update** refreshes managed Git checkouts. **Pack** exports local Mac projects. **JSON Tidy** is another built-in Python app, using a PEP 723 script and `uv`.

## Which tool fits?

| Tool | Starting point | Who runs the backend? | When you finish |
| --- | --- | --- | --- |
| **SrcStart** | Local Python, Node.js or static project, GitHub repository or recipe | The app’s runner prepares its environment, picks a loopback port and waits for HTTP | Closing the app window stops its supervised processes |
| [Pake](https://pake.run/blog/local-html-desktop-app) | A URL, local HTML or built static files | A localhost URL expects a separately running server. Static output can be embedded. | Closing the wrapper leaves an external server under its own management |
| [Pinokio](https://desktop.pinokio.co/docs/) | A managed workspace with install and launch scripts | Scripts can set up environments, allocate ports and run persistent services | The launcher or a script can stop a service independently of its page |
| Terminal | Your command and browser | You choose the environment, port and process supervisor | You stop the command and any remaining workers |

## Run your own project

Add the release directory to `PATH` to use the CLI. From the checkout, inspect a fixture and try its window before installing anything.

```sh
srcstart doctor
srcstart inspect fixtures/py-http-tool
srcstart run fixtures/py-http-tool
```

`inspect` reads the files without running project code. Detection covers Streamlit, Gradio, FastAPI, Flask, PEP 723, Vite, Next.js, Astro, Node.js server scripts and static sites. For a different command, put [a manifest](docs/ARCHITECTURE.md) named `srcstart.toml` in the project root. Your service should bind to the supplied `HOST` and `PORT`.

```toml
name = "Local dashboard"
command = ["node", "server.mjs", "--port", "{PORT}"]
healthcheck_path = "/"
```

| Task | Command |
| --- | --- |
| Install a local project or a recipe | `srcstart install ./my-tool` or `srcstart install recipe:csv-lens` |
| Install a Git repository | `srcstart install https://github.com/owner/repo` with the actual owner and repository |
| Find an app ID and refresh a managed checkout | `srcstart list` then `srcstart update <id>` |
| Run in a terminal and stop from another | `srcstart serve ./my-tool` then `srcstart stop <id>` |
| Inspect a failed launch | `srcstart logs <id>` or **Error Doctor → Retry** after fixing the cause |
| Export a Mac app with its source | `srcstart pack ./my-tool -o MyTool.zip` |
| Remove a launcher and its managed environment | `srcstart uninstall <id>` |
| Also remove app data, web storage and logs | `srcstart uninstall <id> --purge-data` |

<details>
<summary>Auto-Doctor checks installed tools, WebView, loopback and disk space</summary>

![Auto-Doctor in Studio after the recording](docs/media/auto-doctor.png)

</details>

## Design Tradeoffs (Honest Notes)

- **A launcher stays small by reusing the machine.** SrcStart uses the system WebView. Plain Python scripts need Python. Managed Python projects need `uv` for setup, and Node projects need their runtime and package manager. First use may download dependencies. Static sites run inside the runner.
- **Offline restart depends on an intact environment.** Unchanged `requirements.txt`, `pyproject.toml`, `uv.lock` and framework let SrcStart reuse a prepared virtual environment without invoking uv. PEP 723 uses uv’s script cache. A project can still make network requests of its own.
- **Port fallback changes browser storage.** The preferred loopback port is stable for an app ID. If occupied, a different port means a different web origin. Keep important app files under `SRCSTART_DATA_DIR`.
- **Local installs point to your source.** Moving it breaks the launcher. A Mac ZIP embeds source and runner, so check the contents before sharing. The recipient still needs the runtimes. Mac signatures are ad hoc and the build is not notarized.
- **Run code you trust.** Project commands and package installers run with your user permissions. Isolation separates dependencies. It does not confine arbitrary code. Closing a window reaps the managed process group or Windows Job. A process that deliberately detaches may escape it.
- **You control deletion.** Close the app before updating or removing it. A modified managed checkout blocks replacement and removal. Local project files stay in place. `SRCSTART_HOME` and `SRCSTART_APPS_DIR` override the default state directory (`~/.srcstart`) and launcher directory. macOS also keeps WebKit storage per app.

## Measured on macOS

These local install times include signing. Launching a project and downloading its dependencies take additional time. The native splash still misses the cold-start target. The [test record](docs/ROADMAP.md) includes cold-start results, framework runs and platform coverage. Windows native execution still needs confirmation on a Windows host.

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

## Verify

Run these checks on macOS with Xcode Command Line Tools, Rust, Git, Python, uv, Node.js and npm. The native checks need a graphical session. The packaging checks download a checksum-verified copy of actionlint if needed. The final gate also needs the Python packages `markdown-it-py` and `Pillow`.

- `scripts/verify-background.sh` checks the Rust workspace, signed installs, offline reuse, port conflicts and process cleanup without opening windows.
- `scripts/verify-m5.5.sh` also exercises native windows below the Mac desktop, Studio actions, storage, portable apps and packaging. Set `SRCSTART_VERIFY_FRAMEWORKS=1` to include registry-backed FastAPI, Flask and Vite. On arm64, use `--record` to refresh the benchmark snapshot.
- `scripts/verify-m6.sh` checks the clean checkout, linked files, demo and native lifecycle. See [reproduction instructions](docs/LAUNCH_NOTES.md#reproducing-the-recording) for the recording tools.

[Architecture](docs/ARCHITECTURE.md) · [Roadmap and evidence](docs/ROADMAP.md) · [Agent skill](skills/srcstart/SKILL.md) · [MIT](Cargo.toml)
