# SrcStart

[English](README.md) · [架构设计](docs/ARCHITECTURE.md) · [验收记录](docs/ROADMAP.md)

把本地 Web 项目装成桌面应用。点击图标后，SrcStart 启动服务并用系统 WebView 显示页面。关闭窗口时，它会回收受管理的后端进程树。静态网站由运行器直接提供服务。安装好的应用可以独立启动，无需先打开 Studio。

## 快速上手

在仓库根目录用 Rust 和 Cargo 构建。把 `srcstart` 和 `srcstart-runner` 放在同一目录，之后安装项目会复用编译好的运行器。

```sh
cargo build --release --locked --workspace
./target/release/srcstart
```

打开 Studio 后，可以拖入文件或文件夹，粘贴 GitHub 仓库地址，或从配方页安装 **Paper**。在 Paper 里写一条笔记，关窗重开就能检查内容是否保存。Studio 也可以查看运行状态、日志、数据目录和环境诊断。

| 系统 | 构建及运行环境 | 安装结果 |
| --- | --- | --- |
| macOS | Xcode 命令行工具、WKWebView | 在 `~/Applications` 下生成带临时签名的 `.app` |
| Windows | MSVC 构建工具、WebView2 | 通过桌面 `.cmd` 启动应用专属的运行器 |
| Linux | GTK、WebKitGTK 4.1，构建时还需开发包 | 在 `~/.local/share/applications` 下生成 `.desktop` |

Ubuntu 依赖见 [CI 配置](.github/workflows/ci.yml)。[手动构建工作流](.github/workflows/release.yml)收集 Mac 磁盘映像和压缩包、Windows 可执行文件和当前用户安装程序、Linux 压缩包和 AppImage。AppImage 需要系统提供 WebKitGTK。

## 命令行

将构建产物所在目录加入 `PATH` 后，在仓库根目录执行以下命令。

```sh
srcstart doctor
srcstart inspect fixtures/py-http-tool
srcstart run fixtures/py-http-tool
srcstart install recipe:paper
srcstart list
# 在 Studio 打开 Paper，然后依次关闭 Paper 和 Studio。
srcstart studio
srcstart logs paper
srcstart uninstall paper --purge-data
```

想在终端里运行服务，可执行 `srcstart serve fixtures/py-http-tool`，在另一个终端执行 `srcstart stop py-http-tool` 停止服务。安装 GitHub 项目时，把 `srcstart install https://github.com/owner/repo` 中的所有者和仓库名换成真实值。用 `srcstart update <id>` 更新。托管仓库有本地改动时，更新和卸载会暂停。

- **Python** 普通脚本使用系统解释器。PEP 723 脚本和托管依赖的项目使用 `uv`。可识别 Streamlit、Gradio、FastAPI 和 Flask。启动前请装好项目需要的运行时。
- **Node.js** 支持直接运行服务脚本，也能识别 Vite、Next.js、Astro 和项目的 start 或 dev 脚本。安装 Node 和锁文件对应的包管理器。有依赖的项目在隔离的工作副本中运行。
- **静态网站** 可以使用含 `index.html` 的文件夹或单个 HTML 文件。应用 ID 决定首选回环端口。端口被占用时会自动顺延，浏览器的存储来源也会随端口改变。

自定义后端可以在项目根目录放置 `srcstart.toml`。启动命令需要在分配的端口上提供 HTTP 服务。SrcStart 会传入 `HOST` 和 `PORT`，并替换命令参数中的 `{PORT}`。

```toml
name = "本地仪表盘"
command = ["node", "server.mjs", "--port", "{PORT}"]
healthcheck_path = "/"
```

## 数据管理与便携导出

本地安装会引用原项目目录，请保留其位置。托管源码、环境、日志和应用数据默认存放在 `~/.srcstart`。可通过绝对路径 `SRCSTART_HOME` 和 `SRCSTART_APPS_DIR` 分别指定数据目录和启动器目录。macOS 上的浏览器数据由 WebKit 分应用管理。

先关闭应用，再执行 `srcstart uninstall <id>` 移除启动器、注册信息、托管仓库和运行环境。追加 `--purge-data` 会同时清理应用数据、浏览器存储和日志。原始本地项目会保留。

在 macOS 执行 `srcstart pack fixtures/py-http-tool -o Counter.zip` 可导出内含源码和运行器的应用。接收方仍需安装项目依赖的运行时。应用使用临时签名，分享前请检查压缩包内容。项目命令和依赖安装程序以当前用户的权限执行，请只运行可信代码。

## macOS 实测

<!-- measured:start -->
2026-12-22 · macOS 27.3 · arm64 · release · [原始测量记录](docs/benchmarks/m5-macos-arm64.json)

| 测量项目 | 实测结果 |
| --- | ---: |
| `srcstart` 含 Studio | 4.939 MB |
| `srcstart-runner` | 2.323 MB |
| 静态页面空闲时的运行器 RSS | 93.6 MiB |
| 进程入口到原生窗口可见 | 179.4 ms |
| 进程入口到 HTML 首帧 | 469.1 ms |
| 静态应用重启后的地址 | `http://127.0.0.1:43334/` |
| 签名安装 · `static-hello` | 102.0 ms |
| 签名安装 · `py-http-tool` | 99.4 ms |
| 签名安装 · `py-uv-pep723` | 99.5 ms |
| 签名安装 · `node-web-tool` | 101.7 ms |
| 关窗到运行器退出 · `py-http-tool` | 493.4 ms |
| 关窗到运行器退出 · `py-uv-pep723` | 498.3 ms |
| 关窗到运行器退出 · `node-web-tool` | 498.4 ms |

每个本地样例签名安装 3 次，取中位数。静态页面加载后、截图前，用 `ps` 采集运行器 RSS 5 次，取中位数，不含独立 WebKit 进程。每次关窗后都复查了进程和监听端口。

```text
$ srcstart --version
srcstart 0.1.0
$ srcstart recipes
paper	Paper	builtin:paper
uuid	UUID Desk	builtin:uuid
it-tools	IT Tools	https://github.com/CorentinTh/it-tools
drawio	draw.io	https://github.com/jgraph/drawio
markdown-it	Markdown Preview	https://github.com/markdown-it/markdown-it.github.io
mermaid	Mermaid Live Editor	https://github.com/mermaid-js/mermaid-live-editor
clippy	Clippy	https://github.com/bennettfeely/clippy
patterns	CSS Patterns	https://github.com/LeaVerou/css3patterns
```
<!-- measured:end -->

## 复现验收

日常在 macOS 上执行 `scripts/verify-background.sh`。它会检查格式、Clippy、单元测试、签名安装、真实服务、端口冲突和进程回收，全程不打开图形窗口。

完整验收 `scripts/verify-m5.sh` 会打开原生窗口并操作菜单，适合在空闲的 macOS 桌面或 CI 主机运行。需准备好 Python、uv、Node.js、npm 和 Git。每轮验收都使用 `.srcstart-test-home` 下的新目录。脚本会对照留档数据核对两份 README，并把本次采样结果写入测试目录。要更新公开数据，在 arm64 上运行 `scripts/verify-m5.sh --record`。

设置 `SRCSTART_VERIFY_FRAMEWORKS=1` 可以联网下载依赖，额外验证 FastAPI、Flask 和 Vite 的原生窗口。若本机缺少 actionlint，首次验收会下载并校验固定版本的压缩包。

## 许可证

MIT
