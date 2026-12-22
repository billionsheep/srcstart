---
name: srcstart
description: Inspect a local Python, Node or static web tool and turn it into an installed desktop launcher or a portable macOS app with SrcStart. Use for desktop packaging, launch diagnosis and “ship to Dock” requests.
---

# Ship a tool with SrcStart

Use the prebuilt `srcstart` and sibling `srcstart-runner`. Check `srcstart doctor` for the runtime the project uses. For a source checkout, build the workspace in release mode once if the binaries are missing.

- Inspect local code with `srcstart inspect <target>`. Check the working directory, command, loopback host, health path and app ID. Keep credentials out of the manifest and shared output.
- If detection chooses the wrong entry, put an explicit `srcstart.toml` in the project root when editing is authorized. Prefer an argv array. The supervisor sets `HOST=127.0.0.1`, supplies `PORT` and expands `{PORT}` in arguments and environment values.
- For a test, point both `SRCSTART_HOME` and `SRCSTART_APPS_DIR` to fresh absolute paths under a private temporary directory. Use `srcstart run <target>` for a window without registration. Opening the app can execute source and install dependencies.
- For an install, use `srcstart install <target>` and verify the printed path with `srcstart list`. Accepted remote targets include `https://github.com/owner/repo` and names from `srcstart recipes` prefixed with `recipe:`. Review unfamiliar projects before launching. On macOS verify the resulting app with `codesign --verify --deep --strict "<path>"`.
- For a portable Mac export, inspect the project contents for private files first. Use `srcstart pack <project> -o <new-path.zip>`. Pass the project directory when a script needs sibling assets. Extract into a separate directory and exercise the copied app. Tell the recipient which external runtime is required.
- If launch fails, inspect `srcstart logs <id>` and the Error Doctor view. After testing, close the window and check the recorded process group and listener have exited. Use `srcstart stop <id>` for a supervised service still running.

Report the app ID, actual output path, verified launch state and any missing runtime. An installed app is discoverable from Applications. Pinning it in the Dock is a separate user preference.
