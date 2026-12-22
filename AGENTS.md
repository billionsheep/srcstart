# SrcStart — Agent Continuous Execution Rules

You are building **SrcStart** (`srcstart`): an open-source native desktop app runner (`Rust` + system `WebView` via `tao`/`wry`) that turns any GitHub repository, local Python/Node project (`Streamlit`, `Gradio`, `FastAPI`, `Flask`, `Vite`, `Next.js`, `Express`, PEP 723 `.py` script), or static web folder into a **~5 MB standalone native desktop app** (`.app` on macOS Dock/Spotlight, `.exe`/`.lnk` on Windows Desktop/Start Menu, `.desktop` on Linux) with isolated `uv`/Node environments, sticky zero-conflict loopback ports, instant native splash-to-app transition, and zero-orphan process-tree reaping on window close.

## 1. Resume & Single-Milestone Discipline

1. Always read [docs/ROADMAP.md](docs/ROADMAP.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) first.
2. Execute milestones strictly in order (`M0` -> `M1` -> `M2` -> `M3` -> `M4` -> `M5` -> `M6`).
3. Work on **one milestone (or one atomic sub-task) at a time**, run its real automated verification gate, update the checkbox & evidence summary in [docs/ROADMAP.md](docs/ROADMAP.md), and create a **clean atomic Git commit** before moving to the next milestone.

## 2. Hard Anti-Slop & Anti-Toy Guardrails

- **NO Fake Mocks**: Integration tests MUST execute against real local sample apps (`fixtures/` containing real Python HTTP/FastAPI/Streamlit-style scripts, real Node servers, and real static apps), spawn real OS processes, generate real macOS `.app` bundles in an isolated test directory (`.srcstart-test-home/`), open real native `tao`/`wry` windows when testing GUI/runner paths, verify window existence & non-blank screenshots, and verify via `ps`/`pgrep`/`lsof` that **zero orphan child processes or bound ports remain** after closing.
- **NO Host Pollution**: During automated tests, ALWAYS override `SRCSTART_HOME` and `SRCSTART_APPS_DIR` to `.srcstart-test-home/` inside the workspace (or `$TMPDIR`) so tests never litter the user's real `~/Applications` or `~/.srcstart` unless explicitly running a manual interactive install.
- **NO Premature Marketing Bloat**: Do NOT generate press kits, fake promo videos, posters, or social copy before **M0–M5** engineering gates pass 100%. Keep binary blobs (`.mp4`, `.zip`, `.dmg`, `.app`) out of Git commits.
- **NO Heavy Recompilation for End Users**: Follow the Two-Binary Architecture in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Installing an app (`srcstart install ...`) MUST package/hardlink the prebuilt `srcstart-runner` binary + `app.toml` + `.icns`/`.ico` in **< 2 seconds**, never requiring end users to invoke `cargo build`.

## 3. Git Commit & Multi-Push Hygiene

The user pushes commits incrementally to GitHub across multiple sessions:
- Keep every commit small, compiling (`cargo check --workspace && cargo test --workspace`), and self-contained.
- Use Conventional Commits: `feat(detect): ...`, `feat(supervisor): ...`, `feat(runner): ...`, `test(m2): ...`, `docs(roadmap): ...`.
- Run `git status` before committing to ensure no `.DS_Store`, `target/`, `.app/`, `.zip`, or large binary artifacts enter Git history.
- Never push to a public remote, delete `_archive/` or `research/`, or publish releases without explicit user instruction.
