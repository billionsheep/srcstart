# SrcStart Continuous Execution Roadmap (M0 – M6)

Each milestone MUST end with:
1. Passing `cargo test --workspace` and its dedicated `scripts/verify-mX.sh` real-system gate.
2. Recording actual measured verification output under the milestone's **Evidence** block below.
3. Making a clean atomic Git commit (`git status` clean, zero binary bloat) ready for `git push`.

---

## [x] M0 · Cargo Workspace Skeleton, Manifest Schema & Real Test Fixtures

- **Scope**:
  - Initialize Cargo workspace (`crates/srcstart-core`, `crates/srcstart-runner`, `crates/srcstart-cli`).
  - Implement `AppManifest` (`app.toml` / `srcstart.toml`) serialization, `$SRCSTART_HOME` / `$SRCSTART_APPS_DIR` path isolation, and FNV-1a sticky loopback port allocator (`43100–43999`) with collision fallback test.
  - Create 4 real runnable fixtures under `fixtures/` (`static-hello`, `py-http-tool`, `py-uv-pep723`, `node-web-tool`).
  - Add `scripts/verify-m0.sh`.
- **Hard Gate (`scripts/verify-m0.sh`)**:
  - `cargo build --workspace` and `cargo test --workspace` pass with 0 errors.
  - Port collision unit test proves occupied sticky port cleanly falls back to next free loopback port.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `scripts/verify-m0.sh` passed in 1.075 s with a warm build cache. Workspace build/check, six tests, fmt and Clippy passed. Debug CLI 667,176 bytes, runner 2,205,968 bytes.
  - Real loopback reservations forced 43242 → 43243 → 43244, then 43242 after release. Exhaustion used a kernel port.
  - Static, Python, uv script and Node all returned HTTP 200. Groups 3653, 3657, 3663 and 3668 disappeared after TERM. Socket probes and `lsof` confirmed zero listeners on 54479, 54486, 54491 and 54496.

---

## [x] M1 · Deterministic Stack Detector & Native Icon / `.app` Bundle Pipeline

- **Scope**:
  - Implement `srcstart_core::detect` covering `srcstart.toml`, `StaticDir`, Python (`Streamlit`, `Gradio`, `FastAPI`, `Flask`, PEP 723 `.py`, generic `pyproject.toml`/`requirements.txt`), and Node (`Vite`, `Next.js`, generic `package.json`, `.js`/`.mjs`).
  - Implement `srcstart_core::icon`: extract existing `.png`/`.ico`/`.svg` or render a crisp deterministic squircle monogram PNG + macOS multi-size Retina `.icns` (and `.ico` generator for cross-platform support).
  - Implement `srcstart_core::bundle`: package prebuilt `srcstart-runner` + `Info.plist` + `AppIcon.icns` + `app.toml` into a valid, ad-hoc codesigned macOS `.app` bundle (plus Linux `.desktop` & Windows launcher script/metadata emitters), and `uninstall` with zero residue.
  - Wire `srcstart inspect <target>`, `srcstart install <target>`, `srcstart list`, and `srcstart uninstall <id>` in `srcstart-cli`.
- **Hard Gate (`scripts/verify-m1.sh`)**:
  - Using isolated `SRCSTART_HOME` & `SRCSTART_APPS_DIR` inside `.srcstart-test-home/`, `srcstart install` packages all 4 fixtures in **< 2.0 seconds per app** without invoking `cargo build`.
  - `codesign --verify --deep --strict` passes on every generated `.app`, `AppIcon.icns` is non-empty valid ICNS, and `srcstart uninstall` removes 100% of bundle + metadata files.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `scripts/verify-m1.sh` passed in 4.967 s with 10 tests. Release CLI 2,463,952 bytes, pre-GUI runner 630,400 bytes.
  - Install wall times with an empty PATH were 95.4 ms static, 89.5 ms Python, 93.9 ms PEP 723 and 89.5 ms Node. All four passed `codesign --verify --deep --strict` and `iconutil` decoded all ten sizes/scales per icon.
  - The prebuilt runner hash stayed unchanged. Duplicate installs were refused and uninstall left zero bundles and zero metadata files. Packaging starts no backend.

---

## [x] M2 · Isolated Runtime Provisioner (`uv` / Node) & Zero-Orphan Process-Group Supervisor

- **Scope**:
  - Implement `srcstart_core::runtime`: isolated Python venv / PEP 723 execution via `uv` (sharing global cache, zero global `pip` mutation) and Node dependency check/install, plus local static loopback server for `StaticDir` apps.
  - Implement `srcstart_core::supervisor`: Unix `setpgid(0, 0)` process-group spawning (and Windows Job Object `cfg(windows)` module), rotating log capture, healthcheck poller, and `-pgid` `SIGTERM` -> `SIGKILL` process-tree reaper + stale crash-lock cleanup.
  - Implement `srcstart doctor` (**Auto-Doctor**) diagnosing `uv`, `node`, `git`, `sips`/`iconutil`, WebView availability, loopback bind, and disk space with structured JSON & human output.
- **Hard Gate (`scripts/verify-m2.sh`)**:
  - Boot a multi-process fixture (parent Python/Node server that explicitly forks a child worker subprocess!), wait for HTTP healthcheck `200 OK`, intentionally occupy its primary sticky port in a parallel test to verify automatic fallback port injection, then trigger supervisor shutdown and assert via `ps`/`kill -0` and `lsof` that **BOTH parent AND grandchild PIDs are 100% gone within 2 seconds**.
  - Fault-injection tests for `srcstart doctor` verify accurate detection when a binary is missing from `PATH`.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `scripts/verify-m2.sh` passed in 9.802 s. Release CLI 2,944,992 bytes, pre-GUI runner 648,160 bytes. All eight doctor checks passed. With only uv absent from PATH, only uv failed.
  - Occupied 43702 → HTTP 200 on 43703. Parent 6555 and TERM-resistant worker 6557 were gone in 1,727.7 ms including `ps`, signal 0, group scan, `lsof` and socket checks. Restart on 43702 stopped in 180.2 ms.
  - SIGKILL of the owner triggered guardian 6589 before restart. Killing both owner and guardian exercised signature-checked recovery of group 6630 on restart. Static (no child), PEP 723, Node, isolated uv venv and local offline npm dependency all passed. Forced startup failure rotated logs and left no run files. Windows Job Object runtime coverage belongs to the Windows CI job.

---

## [x] M3 · Native `srcstart-runner` Window (`tao` + `wry`), `< 80ms` Splash & Error Doctor UI

- **Scope**:
  - Implement real native desktop window in `crates/srcstart-runner` using `tao` + `wry` (`WKWebView` on macOS, `WebView2` on Windows, `webkit2gtk` on Linux).
  - Instant inline Splash UI (`< 80ms` startup) streaming live boot stages from `supervisor`, seamlessly navigating to `http://127.0.0.1:<port>` on healthcheck pass.
  - In-window **Error Doctor View** when a target script crashes on startup (displays formatted stderr traceback, diagnosis hint, Retry & Copy Diagnostic buttons instead of a blank white WebView!).
  - Native window polish: proper app title, menu bar shortcuts (`Cmd+Q`, `Cmd+R`, `Cmd+W`, Copy/Paste/Select All — critical on macOS `tao`!), external `https://` link opening in system browser, and guaranteed `supervisor.shutdown()` on window close / `Cmd+Q`.
  - Wire `srcstart run <target>` and launching installed `<App>.app/Contents/MacOS/srcstart-runner`.
- **Hard Gate (`scripts/verify-m3.sh`)**:
  - Launch an installed fixture `.app` binary directly (`open -n` or direct `Contents/MacOS/srcstart-runner --smoke-Hold-ms` / real GUI window verification), confirm real OS window creation & HTTP render, capture screenshot or DOM title proof, close window, and verify 0 surviving child processes.
  - Launch an intentionally broken fixture (`fixtures/broken-crash/`) and verify `srcstart-runner` cleanly transitions to the Error Doctor state without panicking or leaving zombie processes.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - Functional hard gate `scripts/verify-m3.sh` passed in 45.142 s including compilation and 11 tests. Release CLI 2,945,200 bytes, GUI runner 2,264,800 bytes. WindowServer matched the signed app PID and window number. WKWebView captured nonblank 2200×1520 splash, HTTP page, reload, error, doctor and recovery images, with DOM assertions.
  - **Open performance target** — main to visible native splash took 188.6 ms (AppKit event loop ready at 94.0 ms), above the 80 ms startup target. Drawing after window construction took 39.1 ms. The first inline HTML animation frame arrived at 496.0 ms. The script reports each clock separately.
  - Cmd+W closed 9144 in 172.1 ms. PIDs 9145, 9146, 9149 and the listener on 43702 disappeared. Closing mid-boot took 502.1 ms. A real Python traceback transitioned to Error Doctor, Auto-Doctor and Retry recovered in the same window, then Cmd+Q exited in 338.1 ms. `ps`, signal 0, `lsof` and run-directory checks were clean.

---

## [x] M4 · GitHub URL Install, Curated `recipes/`, Portable Export & Native Drop-Zone Studio GUI

- **Scope**:
  - Support `srcstart install https://github.com/owner/repo` (shallow `git clone --depth 1` into `$SRCSTART_HOME/sources/<app_id>`, plus `srcstart update <app_id>`).
  - Add 6+ curated `recipes/*.toml` presets + `srcstart recipes` / `srcstart install recipe:<name>`.
  - Implement `srcstart pack <target> -o <dist.zip>` producing a self-contained shareable macOS `.app` bundle directory/archive (with embedded source + `srcstart-runner` + friendly first-run `uv`/Node check) so non-coders can double-click and run a vibe-coded tool!
  - Implement `srcstart studio` (default when `srcstart` is opened with no CLI args / as `SrcStart.app`): tactile, fast native GUI window featuring **Drag & Drop Zone**, **GitHub URL input**, **Installed Apps Grid** (live status, Open, Logs, Open Data Dir, Uninstall), **1-Click Recipes**, and **Visual Auto-Doctor**.
  - Add `skills/srcstart/SKILL.md` for Claude Code / Codex / Cursor integration.
- **Hard Gate (`scripts/verify-m4.sh`)**:
  - End-to-end test cloning a local bare Git repo URL (`file:///...` & GitHub URL parser tests), installing via recipe, exporting a portable `.app` via `srcstart pack` and running it from a clean temp directory, and rendering `srcstart studio` cleanly with zero JS/console errors.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `SRCSTART_VERIFY_NETWORK=1 scripts/verify-m4.sh` passed in 79.663 s, 13 tests. CLI including Studio 4,938,464 bytes, runner 2,285,920 bytes. Bare file URL depth-one clone and signing took 158.8 ms. Update rendered the new page. Dirty checkout protection and rollback on incompatible rename passed.
  - Both embedded recipes rendered. Six GitHub clones passed strict signature verification and uninstall (IT Tools d505845, draw.io 1c1cfd3, markdown-it 7f09e8d, Mermaid 2353aa0, Clippy 2f8d599, CSS Patterns 98adf4d). These six were packaged without running upstream scripts.
  - A 1,139,974-byte ZIP ran after moving the original project. Window 11353 closed in 502.5 ms with PIDs 11354, 11355, 11358 and port 43135 gone. Signature still valid after launch.
  - Studio and the signed no-argument SrcStart.app displayed real windows. Recipe install/open/stop, live status, uninstall confirmation and Auto-Doctor produced zero captured JS/console errors. The project skill passed quick validation.

---

## [x] M5 · Cross-Platform CI (`.github/workflows`) & Fresh-User Cleanroom Audit

- **Scope**:
  - Add `.github/workflows/ci.yml` and `.github/workflows/release.yml` building & testing macOS (`aarch64` + `x86_64` `.dmg`/`.tar.gz`), Windows (`x86_64` `.exe`/installer), and Linux (`x86_64` `.tar.gz`/`.AppImage`).
  - Run a full cleanroom audit (`scripts/verify-m5.sh`): fresh `SRCSTART_HOME`, install -> launch -> sticky-port `localStorage` persistence check across restart -> crash diagnosis check -> portable pack check -> full uninstall zero-residue check.
  - Polish [README.md](../README.md) and [README.zh-CN.md](../README.zh-CN.md) with real benchmark numbers (measured binary size in MB, measured `.app` packaging latency in ms, measured idle RAM, exact CLI outputs).
- **Hard Gate (`scripts/verify-m5.sh`)**:
  - All workspace unit + E2E tests pass, clippy clean (`cargo clippy --workspace -- -D warnings`), `cargo fmt --check` clean, and every single numeric claim in README matches measured output.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `scripts/verify-m5.sh` passed in 112.337 s, including M0–M4, 13 workspace tests, fmt, Clippy with all targets and warnings denied, actionlint, the fresh profile audit, DMG mount and both README checks. Release CLI 4,938,512 bytes, runner 2,323,184 bytes. [Raw samples and CLI output](benchmarks/m5-macos-arm64.json).
  - All 12 signed local installs took 95.84–104.16 ms. Medians were 101.95 ms static, 99.44 ms Python, 99.52 ms PEP 723 and 101.67 ms Node. Idle static runner RSS was 95,824 KiB before screenshots, excluding WebKit helpers. Entry to visible splash took 179.4 ms, HTML 469.1 ms. The M3 cold-start target of 80 ms remains open.
  - Real WKWebView storage on port 43334 survived restart and ordinary uninstall. Purge cleared installed and direct-run profiles. Window 18795 exited in 493.4 ms with PIDs 18796, 18797, 18800 and port 43702 gone. PEP 723 and Node closed in 498.3 and 498.4 ms. Error Doctor rendered. The relocated 1,159,244-byte archive launched on 43135 and its signature survived launch. Purge left no managed files or launchers.
  - Follow-up checks exercised the installed portable source after relocation and verified both the original project and exported signature survived purge. Registry-backed FastAPI, Flask and Vite rendered with isolated dependencies in 9.36, 5.08 and 20.93 s. No workers or listeners survived. `scripts/verify-background.sh` passed separately in 19.962 s without opening windows, including 43702 → 43703 and a TERM-resistant worker reaped in 1,745.5 ms.
  - Both Mac architectures passed strict signing, read-only DMG mount, CLI execution and byte-for-byte archive extraction. DMGs were 3,682,613 bytes arm64 and 3,990,541 bytes x86_64. The Intel build passed the workspace tests and cleanroom under Rosetta on Apple silicon.
  - Ubuntu 24.04 x86_64 userspace under Rosetta in a Linux VM passed check, Clippy, 13 tests and the release build (181 s, CLI 4,413,888 bytes, runner 2,263,792 bytes). WebKitGTK on Xvfb rendered nonblank pixels. Closing via Openbox removed PIDs 263, 272, 277 and port 43703. The 3,484,152-byte AppImage installed a real desktop launcher. GIO opened it on 43334, and PID 373 and its listener disappeared on close. The 2,774,162-byte tarball also ran successfully.
  - Windows x86_64 MSVC all-target Clippy passed. A separate GNU LLVM cross-link produced PE32+ console and GUI executables (3,716,608 and 1,645,568 bytes). Both PowerShell scripts parsed, and the window observer compiled. Native Windows WebView2, Job Object and installer runs still require the Windows runner. GitHub Actions were not triggered.

---

## [x] M5.5 · Offline Python restarts, Windows shortcuts and Studio actions

- Cache project dependencies inside a ready Python virtual environment. Accept tools-only `pyproject.toml` beside `requirements.txt`. Invalidate on stack, requirements, project metadata or lockfile changes.
- Create a Windows Shell Link with the runner, icon and working directory from the private bundle. Check the fields, start the shortcut, and protect a changed shortcut on Windows CI.
- Show the installed icon and Reveal in Studio. Offer Update for managed Git repositories and Pack for local Mac projects. Include CSV Lens and JSON Tidy as working Python recipes.
- **Hard gate** — `scripts/verify-m5.5.sh` runs M0–M5 and checks offline dependency reuse, signed exports, native controls, rendered charts and process cleanup. macOS test windows stay below the desktop. The observer checks their WindowServer layer, process ownership, foreground status and pixels.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - `SRCSTART_VERIFY_FRAMEWORKS=1 scripts/verify-m5.5.sh --record` passed in 152.404 s. M0–M5, 14 Rust tests, fmt, all-target Clippy, actionlint, DMG verification and both READMEs passed. CLI 5,009,840 bytes, runner 2,376,752 bytes. Signed install medians ranged from 95.51 to 99.15 ms. [Measurements and live CLI output](benchmarks/m5.5-macos-arm64.json).
  - The test installed a local wheel with requirements and a Ruff-only project file. With the wheel removed, uv offline, no index and an empty cache, its imported function served HTTP 200 on 43397 in 110.5 ms (initial 244.9 ms). File and stack changes invalidated the stamp. Failed resolution, retry and rebuilding the environment passed.
  - FastAPI with a tools-only project file went from 6.24 s to 1.04 s offline. Flask with project dependencies went from 4.54 s to 0.87 s. Times include the rendered page check. Neither restart wrote a new stamp or created a new uv cache. Vite rendered in 16.71 s. All four built-ins rendered, including a CSV aggregation and PEP 723 JSON formatting.
  - Studio matched the installed PNG layers byte for byte after a source icon changed, updated a checkout from a local bare Git repository, and exported signed ZIPs of 1,084,783 and 1,213,317 bytes. Single-file export excluded its sibling. Reveal controls and destinations were checked without opening the user's file manager.
  - CSV Lens returned 42 from six rows. Cmd+W removed runner 53634, Python 53636 and port 43606. A separate collision forced 43702 → 43703, then PIDs 51692 and 51694 were gone in 1,729.4 ms. The cleanroom measured native draw at 188.04 ms and WebKit snapshot at 562.24 ms. The 80 ms cold-start goal remains open.
  - Windows x86_64 MSVC workspace Clippy passed with all targets. PowerShell field verification, launch through the actual shortcut, WebView2 and changed-link protection are wired into Windows CI. No native Windows host was available in this run.

---

## [x] M6 · Native Mac recording, bilingual guides and release checks

- **Scope** — Install CSV Lens from Studio, open the local Python service in its own window, run both calculations and close it. Record the live process and listener counts in one take. Include the [Auto-Doctor screenshot](media/auto-doctor.png), measured bilingual READMEs and [channel drafts](LAUNCH_NOTES.md).
- **Hard gate** — `scripts/verify-m6.sh` checks the complete Git index under 5,000,000 bytes, GIF under 2,500,000 bytes, all local document links, anchors and images, the recording timeline and both READMEs. Run the background and native Mac regressions. The default mode requires a clean checkout before and after. `--staged` checks the exact candidate tree before committing.
- **Evidence** (2026-12-22, macOS 27.3 arm64)
  - A single ScreenCaptureKit stream captured Studio PID 54123 (window 36373), CSV Lens PID 54198 (window 36380) and the recorder's live monitor. The [GIF](media/demo.gif) uses the first 15 seconds of a 15.53 s take at normal speed, 1132×926, 300 frames, 2,280,870 bytes. Re-encoding the original matched every byte. The separate Auto-Doctor image is 83,627 bytes.
  - Both CSV inputs matched the rendered totals, 42 hours and 168 orders. Cmd+W removed runner 54198, guardian 54202, Python 54203 and the listener on port 43606. Process, group, signal 0, `lsof`, socket and run-state checks finished in 541.6 ms. [Recorded observations and hashes](media/demo.json).
  - The first `scripts/verify-m6.sh --staged` pass took 104.639 s including the original movie comparison and 22.283 s of background checks. CLI 5,009,840 bytes, runner 2,376,752 bytes. All 14 Rust tests passed. The port collision moved 43702 → 43703 and PIDs 55698 and 55700 disappeared in 1,711.9 ms. Offline restart returned HTTP 200 in 113.0 ms.
  - WindowServer confirmed the test windows stayed below the desktop. Cmd+W exited in 189.0 ms with PIDs 56117, 56118, 56119 and 56122 gone. Studio reported zero JS errors. The cleanroom, relocated ZIP, strict signatures and mounted DMG passed. Cold entry to splash was 191.3 ms, still above the 80 ms target.
  - The final index contains 103 paths totaling 2,856,475 bytes. The gate checked 61 relative references across 11 documents. In an isolated copy it rejected broken links, an invalid anchor, missing and truncated images, edited figures, a surviving listener and an oversized index.
