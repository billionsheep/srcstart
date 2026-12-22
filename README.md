# SrcStart

[简体中文](README.zh-CN.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap & Status](docs/ROADMAP.md)

**Run any GitHub repo, Python/Node project, or local script like a native ~5 MB desktop app.**

Drop a folder, a `.py` / `.js` script, or a GitHub URL — **SrcStart** generates a real native desktop application (`~/Applications/<App>.app` on macOS, Desktop & Start Menu app on Windows, `.desktop` on Linux) with its own high-res icon and standalone window. Click the icon to run; close the window and the entire background server tree exits cleanly with zero orphan processes.

> **Project Status**: Active engineering build — follow milestone verification progress in [docs/ROADMAP.md](docs/ROADMAP.md).

## Why SrcStart?

Tools like [Pake](https://github.com/tw93/Pake) wrap **remote URLs** into lightweight native WebView apps, while tools like [ApkStart](https://github.com/RoutineMiku/apkstart) make `.apk` files feel like native desktop apps.

Meanwhile, running a local open-source tool from GitHub or a vibe-coded Python/Node project (`Streamlit`, `Gradio`, `FastAPI`, `Vite`, `Next.js`, `Flask`, `Marimo`) still looks like this:
1. Open Terminal, fight `venv` / Python versions / `npm install`.
2. Hit `Address already in use` on port `3000`, `5173`, `7860`, or `8501`.
3. Lose `localhost` among 60 browser tabs while leaving a black Terminal window open forever.
4. Close the tab and forget 4 orphaned Python/Node servers eating 6 GB of RAM.

**SrcStart eliminates the terminal & manager middleman:**

- **Instant `< 1.5s` App Creation (No Rust Compile Required)**: Uses a precompiled ~4 MB `srcstart-runner` native stub (`tao` + `wry` system WebView) instead of recompiling Rust per app.
- **Zero-Config Stack Detection**: Out-of-the-box support for `Gradio`, `Streamlit`, `FastAPI`/`Uvicorn`, `Flask`, PEP 723 inline-dependency `.py` scripts, `Vite`, `Next.js`, Node servers, static HTML/SPAs, and custom `srcstart.toml` manifests.
- **Isolated Environments via `uv` & Node**: Never touches system `pip`. Python dependencies live in isolated `uv`-managed environments sharing a global hardlink cache.
- **Sticky Loopback Ports**: Hashes each `app_id` into a private loopback port (`127.0.0.1:43100–43999`) with automatic collision fallback — zero port conflicts, while keeping `localStorage` and `IndexedDB` persistent across restarts.
- **Zero-Orphan Process-Tree Reaper**: Supervises backends via Unix process groups (`setpgid` / `-pgid`) and Windows Job Objects (`KILL_ON_JOB_CLOSE`). Closing the window reaps every child worker cleanly.
- **Built-in `Auto-Doctor`**: `srcstart doctor` (and in-window crash diagnostics) checks runtimes, WebView health, ports, and caches with actionable fixes.

## CLI Preview

```bash
# Turn a local Python/Node/static project or single script into a native desktop app
srcstart install ./my-gradio-tool

# Install directly from a GitHub repository or curated recipe
srcstart install https://github.com/owner/cool-local-tool
srcstart install recipe:it-tools

# Run any folder/script immediately in a standalone native window without installing
srcstart run ./dashboard.py

# Check environment health, manage running/installed apps, or remove cleanly
srcstart doctor
srcstart list
srcstart uninstall my-gradio-tool --purge-data
```

## Design Tradeoffs (Honest Notes)

- **System WebView over Bundled Chromium**: SrcStart uses the OS native WebView (`WKWebView` on macOS, `WebView2` on Windows, `webkit2gtk` on Linux) to keep each app wrapper around ~4–5 MB instead of 180 MB+ per Electron copy. Minor CSS/WebAPI differences across OS WebViews can exist compared to desktop Chrome.
- **Delegated Runtimes (`uv` / `node`)**: Rather than reinventing package managers or bundling a 1 GB Conda distribution, SrcStart orchestrates `uv` (auto-bootstrapped in `SRCSTART_HOME/bin` if missing) and Node.js in isolated app directories.
- **Localhost Loopback vs Custom Scheme for Dynamic Backends**: Static apps run zero-server; dynamic Python/Node servers bind strictly to `127.0.0.1` (never `0.0.0.0` by default) on a sticky per-app high port so WebSockets, SSE, and `localStorage` work identically to production browsers without exposing ports on LAN Wi-Fi.

## License

MIT
