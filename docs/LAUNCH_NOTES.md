# SrcStart launch notes

[English README](../README.md) · [中文说明](../README.zh-CN.md) · [Mac recording](media/demo.gif) · [Process readings](media/demo.json) · [Auto-Doctor](media/auto-doctor.png)

Use the public repository as the submission link when available. Link a binary only after its release asset exists. The recording uses a local Python recipe. The figures below refer to this run on macOS.

## Show HN

**Show HN: SrcStart – Open a local Python tool from a desktop icon**

A local web tool often needs a terminal for its server and a browser for its UI. SrcStart gives the tool a desktop launcher. Its runner starts the service on loopback, waits for HTTP and opens a system WebView. Closing that window stops the managed process tree.

Try CSV Lens from Recipes with Python installed. In the recording, the runner, its guardian and Python were alive while the chart was open. After Cmd+W, `ps` found none of those PIDs and `lsof` found no listener on port 43606.

The launcher uses a prebuilt Rust runner. The Python environment and first dependency download are separate. I’d like feedback on projects that start their own workers, particularly what should happen when a worker needs to outlive its window.

## Reddit

### r/SideProject

**A desktop launcher for small local web tools**

SrcStart turns a Python, Node.js or static project into a desktop entry. The included CSV Lens recipe takes a table, groups it in Python and shows a chart. You can quit the manager and keep using the installed app. I’m interested in which setup steps still get in the way for small local tools.

### r/macapps

**A Mac launcher that shuts down its local Python service on close**

SrcStart generates an ad-hoc signed `.app` under `~/Applications`. Reveal locates it in Finder so you can drag it to the Dock. The short recording shows actual process and socket checks. The Mac build uses WKWebView and is not notarized.

### r/LocalLLaMA

**Should a local model server share its UI’s lifetime?**

SrcStart stops a managed backend when its app window closes. That works for a small Python utility. A model server shared across clients may need to stay running. How do you split the UI process from a shared inference service? The attached example measures a CSV utility. It contains no inference benchmark.

### r/Cursor

**A way to reopen a generated local tool after closing the editor**

Drop the project into SrcStart. For a custom launch command, put `srcstart.toml` at the project root and make the web server use the supplied port. Inspect the command and dependencies before running generated code. The installed launcher opens independently of the editor.

## X

Turn a local Python tool into a desktop app. In this 15-second Mac recording, CSV Lens runs two calculations. Close its window and the live checks go from 3 processes and 1 listener to zero. Built with Rust and the system WebView.

## B 站

**标题**　把 Python 小工具放进桌面，关窗后还有后台进程吗？

| 实录时间 | 画面 | 口播 |
| --- | --- | --- |
| 0–4 秒 | Studio 的 Recipes 页，安装 CSV Lens | 在 Studio 里，装个 Python 表格工具。 |
| 4–7 秒 | 从应用库打开独立窗口 | 点打开，服务跟着启动。 |
| 7–12 秒 | 汇总工时，再换成订单表 | 工时合计四十二，换张表，订单一百六十八。 |
| 12–15 秒 | 关闭窗口，底栏读数归零 | 关窗，三个进程和端口监听都清了。 |

## 抖音

**标题**　关掉 Python 小工具，端口还占着吗？

用同一条实录，保留下方监测栏。口播如下。

> 装好这个 Python 工具，点开就能用。看底下，三个进程，一个端口在监听。算完工时，再算订单。关窗。进程数归零，监听也没了。

## Reproducing the recording

Run [the recorder](../scripts/record-demo.sh) from a macOS graphical session with ScreenCaptureKit recording access, a display large enough for the Studio window and monitor, Xcode Command Line Tools, Rust, Python and FFmpeg. The recorder needs macOS 15 or later. It checks permission before recording.

```sh
scripts/record-demo.sh
```

The script signs and runs Studio and the bundled CSV Lens recipe in an isolated test directory. It uses the real WebView controls and the installed Cmd+W menu item. It does not move the system pointer. One ScreenCaptureKit stream includes only the selected Studio, app and monitor windows. The bottom strip belongs to the recorder. It reads live `ps` and `lsof` results. The script checks the process group, individual PIDs, run state and socket after close.

The script keeps the original movie and the GIF, a JSON record and a separate WKWebView screenshot in the printed test directory. The GIF uses the first continuous 15 seconds at normal speed. Review the take and its measurements together before replacing the files in [media](media/). Keep the raw movie outside Git.

Run [the final gate](../scripts/verify-m6.sh) with Python packages `markdown-it-py` and `Pillow`, plus the workspace test prerequisites listed in the [README](../README.md#verify). It validates existing media and reruns the lifecycle checks without starting another recording.

To check the original take as well, set `SRCSTART_CAPTURE_SOURCE` to the absolute path of the recorder’s `take.mp4` before running the gate. Use the same FFmpeg build as the recorder. The check compares the raw file hash and re-encodes the GIF for a byte-for-byte comparison.
