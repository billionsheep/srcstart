# SrcStart Technical Architecture

## 1. Design Philosophy ("ApkStart UX + Pake Footprint for Local Code")

1. **No Manager Lock-in**: Users should launch their installed tools straight from **macOS Dock / Spotlight** or **Windows Desktop / Start Menu**, NOT by opening a bloated 1 GB dashboard first.
2. **Instant Packaging (< 1.5s)**: End users must NEVER wait 4 minutes for `cargo build` just to wrap a script. We compile `srcstart-runner` once; `srcstart install` clones/hardlinks `srcstart-runner` into a native OS bundle alongside `app.toml` and generated native icons.
3. **Zero Host Pollution & Zero Orphans**: Isolated data root (`SRCSTART_HOME`), isolated loopback port binding (`127.0.0.1`), and OS-kernel-enforced process group / job object termination.

---

## 2. Cargo Workspace Layout

```text
srcstart/
├── Cargo.toml                  # Workspace root
├── crates/
│   ├── srcstart-core/          # Manifest schema (app.toml / srcstart.toml), stack detector,
│   │                           # sticky port allocator, uv/node env builder, Auto-Doctor checks,
│   │                           # process-group supervisor, healthcheck poller, icon pipeline,
│   │                           # OS bundle emitters (macOS .app, Windows .lnk, Linux .desktop)
│   ├── srcstart-runner/        # Lightweight (~4 MB) native window binary (tao + wry):
│   │                           # reads bundled/linked app.toml -> renders <80ms instant splash HTML
│   │                           # -> boots supervised backend -> navigates WebView on healthcheck OK
│   │                           # -> reaps entire process group on window close / crash
│   └── srcstart-cli/           # `srcstart` binary:
│                               # CLI commands (`install`, `run`, `list`, `logs`, `stop`,
│                               # `uninstall`, `doctor`, `pack`, `studio`) + Drop-Zone Studio UI
├── fixtures/                   # Real runnable minimal sample projects for deterministic E2E tests:
│   ├── static-hello/           # Pure HTML/JS/CSS zero-server app
│   ├── py-http-tool/           # Zero-dep Python HTTP web app reading PORT env
│   ├── py-uv-pep723/           # PEP 723 single-file Python web tool managed via `uv run`
│   └── node-web-tool/          # Node.js HTTP web tool reading PORT env
├── recipes/                    # Community 1-file TOML recipes for popular open-source local tools
├── skills/srcstart/SKILL.md    # Agent skill for Claude Code / Codex / Cursor ("ship to Dock")
└── scripts/                    # Milestone verification gates (`verify-m0.sh` .. `verify-m6.sh`)
```

---

## 3. Core Subsystems Specification

### 3.1 Stack Detector (`srcstart_core::detect`)

Given a local directory, single file, or cloned Git repository, inspect files deterministically in priority order:

1. **Explicit `srcstart.toml`**: Highest priority; user/recipe defines `name`, `command`, `port_env` or `port_arg`, `healthcheck_path`, `window` dimensions, `icon`, `env`.
2. **Single-File Script**:
   - `*.html`: Mode = `StaticDir` (parent dir or single file served via local loopback static responder in `srcstart-runner` — zero external child process!).
   - `*.py`: Scan imports / PEP 723 header (`# /// script`).
     - Imports `streamlit` -> `uv run streamlit run <file> --server.port {PORT} --server.address 127.0.0.1 --server.headless true`
     - Imports `gradio` -> `uv run <file>` with `GRADIO_SERVER_PORT={PORT}`, `GRADIO_SERVER_NAME=127.0.0.1`
     - Imports `fastapi` + `uvicorn` or `flask` -> pass `PORT={PORT}`, `HOST=127.0.0.1`
     - Otherwise -> run via `uv run <file>` (if PEP 723 / `pyproject.toml` / `requirements.txt`) or `python3 <file>` with `PORT={PORT}`
   - `*.js` / `*.mjs`: `node <file>` with `PORT={PORT}`, `HOST=127.0.0.1`.
3. **Project Directory**:
   - Python (`pyproject.toml` or `requirements.txt` + `app.py` / `main.py` / `server.py` / `webui.py`): detect Streamlit / Gradio / FastAPI / Flask entrypoint and provision `$SRCSTART_HOME/envs/<app_id>/venv` via `uv venv` and `uv pip install`. Only nonempty `[project].dependencies` makes `pyproject.toml` a requirements source. A SHA-256 stamp covers the stack and the names, presence, lengths and contents of `requirements.txt`, `pyproject.toml` and `uv.lock`. A matching stamp with the interpreter and `pyvenv.cfg` present bypasses uv. An interrupted install leaves no reusable stamp. PEP 723 single scripts use uv's script environment separately.
   - Node (`package.json`): detect lockfile (`pnpm-lock.yaml`, `bun.lock*`, `package-lock.json`), detect `Vite` / `Next.js` / `Astro` / generic `start` or `dev` script, pass `--port {PORT} --host 127.0.0.1` (for Vite/Astro) and `PORT={PORT}` env.
   - Pure Static (`index.html` with no backend manifest): Mode = `StaticDir`.

### 3.2 Sticky Loopback Port Allocator (`srcstart_core::port`)

- Compute deterministic preferred port: `43100 + (fnv1a_32(app_id) % 800)`.
- Check `TcpListener::bind(("127.0.0.1", preferred))`. If free, use it! If occupied, scan upward `preferred + 1 .. 43999` (then OS ephemeral fallback).
- **Why this matters**: Preserves origin (`http://127.0.0.1:<sticky_port>`) across 99% of restarts so `localStorage`, `IndexedDB`, and cookies survive restarts!

### 3.3 Process-Group Supervisor & Zero-Orphan Reaper (`srcstart_core::supervisor`)

- **Unix (macOS / Linux)**:
  - Spawn child with `CommandExt::process_group(0)` (`setpgid(0, 0)`), redirecting stdout/stderr to rotating ring log `$SRCSTART_HOME/logs/<app_id>.log`.
  - Write runtime state file `$SRCSTART_HOME/run/<app_id>.json` (`pid`, `pgid`, `port`, `started_at`).
  - On stop / window close / drop: send `libc::kill(-pgid, libc::SIGTERM)`, poll process group liveness up to `1500ms`, then send `libc::kill(-pgid, libc::SIGKILL)` if any descendant survives, and remove state file.
  - On startup: scan stale `run/<app_id>.json` files from previous crashes and clean up any orphaned process group if its executable signature matches.
- **Windows (Cross-platform target)**:
  - Assign spawned child to a Win32 Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.

On Windows the desktop shortcut `<DisplayName>.lnk` uses the Shell Link API. Its working directory is `$SRCSTART_HOME/bundles/<app_id>`. The target is `srcstart-runner.exe` there, with `AppIcon.ico` at index zero and no arguments. Uninstall reads these fields back before removing the shortcut.

### 3.4 Native App Bundle Layout (macOS `.app` First-Class Citizen)

On macOS, `srcstart install` creates `$SRCSTART_APPS_DIR/<DisplayName>.app` (default `~/Applications/<DisplayName>.app`):

```text
<DisplayName>.app/
└── Contents/
    ├── Info.plist              # CFBundleIdentifier = dev.srcstart.app.<app_id>,
    │                           # NSHighResolutionCapable = true, LSUIElement = false
    ├── MacOS/
    │   └── srcstart-runner     # Copied/hardlinked prebuilt native runner binary (+ ad-hoc codesign)
    └── Resources/
        ├── AppIcon.icns        # Extracted repo icon or deterministic squircle monogram icon
        └── app.toml            # Resolved execution manifest pointing to project/env/data dirs
```

Ad-hoc sign generated `.app` bundles on macOS (`codesign --force --deep -s - <App>.app`) so Apple Silicon Gatekeeper / LaunchServices launches them cleanly without "damaged app" prompts.

### 3.5 `< 80ms` Native Window Lifecycle (`srcstart-runner`)

1. Window opens immediately via `tao` + `wry` using inline Splash HTML (dark/light OS-matched, app icon, boot stage indicator, elapsed timer).
2. Background thread runs `supervisor` boot + HTTP/TCP healthcheck (`127.0.0.1:<port>` every `80ms`, timeout configurable default `60s` for first-run dependency sync, `20s` warm start).
3. As stdout/stderr lines stream in, progress updates reach the splash screen.
4. On healthcheck `200..399` (or TCP accept + HTTP response): WebView navigates smoothly to `http://127.0.0.1:<port><healthcheck_path>`.
5. On process early exit or timeout: Splash switches in-place to **Error Doctor View** showing the exact stderr tail, common root-cause diagnosis (missing dependency, syntax error, missing API key), and buttons for **Retry**, **Open Logs**, and **Run Auto-Doctor**.
6. On `WindowEvent::CloseRequested` / `Event::LoopDestroyed`: triggers synchronous `supervisor.shutdown()` before exiting `main`.
