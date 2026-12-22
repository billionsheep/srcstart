# SrcStart

[English](README.md) · **[下载安装包](#安装包)** · **[从源码构建](#从源码构建)** · [实测数据](#macos-实测)

**把本地 Python 或 Node.js 工具装成桌面应用。** 点击图标就启动服务，关窗就回收受管进程树，不用一直开着终端。

![在 Studio 安装 CSV Lens，打开独立窗口，完成两次本地统计后关闭 Python 服务](docs/media/demo.gif)

**macOS 真机实录，15 秒一镜到底。** CSV Lens 用 Python 汇总表格。底栏是录制工具实时显示的操作和 `ps`、`lsof` 读数。关窗后，3 个受管进程和 1 个监听端口全部归零。[录制记录](docs/media/demo.json) · [Python 源码](recipes/csv-lens/app.py)

## 快速开始

| 下载安装 | 源码构建 |
| --- | --- |
| 若 **Releases → Assets** 已有[对应系统的安装包](#安装包)，下载后即可使用，无需 Rust 工具链。 | 在仓库根目录执行 `cargo build --release --locked --workspace`，然后[打开 Studio](#从源码构建)。 |

### 安装包

| 系统 | 文件名 | 打开 Studio | 安装项目后得到 |
| --- | --- | --- | --- |
| macOS | `srcstart-macos-arm64.dmg` 或 `srcstart-macos-x86_64.dmg` | 从磁盘映像复制并打开 `SrcStart.app` | `~/Applications` 下带临时签名的 `.app` |
| Windows | `srcstart-windows-x86_64-setup.exe` | 为当前用户安装，从开始菜单打开 SrcStart | 带专属图标、指向独立运行器的桌面 `.lnk` 快捷方式 |
| Linux | `srcstart-linux-x86_64.AppImage` | 赋予执行权限，系统需有 GTK 和 WebKitGTK 4.1 | 应用菜单中的 `.desktop` 入口 |

[手动打包工作流](.github/workflows/release.yml)会生成构建产物。若 Releases 暂无附件，按下方步骤从源码构建。使用命令行时，解压 Mac、Linux 压缩包或下载 Windows 可执行文件后，将 `srcstart` 和 `srcstart-runner` 放在同一目录。

### 从源码构建

安装 Rust 和系统构建工具。macOS 需要 Xcode 命令行工具，Windows 需要 MSVC 和 WebView2，Linux 依赖见 [GTK 和 WebKit 开发包清单](.github/workflows/ci.yml)。

```sh
cargo build --release --locked --workspace
./target/release/srcstart
```

Windows 上打开 `target\release\srcstart.exe`。在 Mac 上还可以执行 `./target/release/srcstart studio --bundle ./SrcStart.app`，用已编译的二进制生成可从 Finder 打开的管理器。

### 体验本地 Python 应用

- 装好 Python 后，进入 **Recipes → CSV Lens → Install**。这个配方随 Studio 提供，只用 Python 标准库。
- 点 **Open**，再点 **Analyze CSV**，切换样例后重新统计。关闭 CSV Lens，Studio 里的状态会变回 **Stopped**。
- 点 **Reveal** 定位启动器。Mac 用户可以从 Finder 把应用拖进 Dock。退出 Studio 后，应用仍能独立启动。

换成自己的项目时，拖入文件夹或脚本，或粘贴 GitHub 仓库地址。**Update** 可以更新托管的 Git 仓库，**Pack** 可以导出 Mac 上的本地项目。另一个内置配方 **JSON Tidy** 使用 PEP 723 脚本和 `uv` 格式化 JSON。

## 如何选择

| 工具 | 从什么开始 | 谁负责启动服务 | 用完以后 |
| --- | --- | --- | --- |
| **SrcStart** | 本地 Python、Node.js、静态项目，GitHub 仓库或配方 | 应用运行器准备环境、选回环端口，等 HTTP 就绪 | 关闭应用窗口，回收受管进程 |
| [Pake](https://pake.run/blog/local-html-desktop-app) | URL、本地 HTML 或已构建的静态目录 | 可以嵌入静态文件。指向 localhost 时，需要自行启动后端 | 关闭窗口后，外部服务仍由原来的启动方管理 |
| [Pinokio](https://desktop.pinokio.co/docs/) | 带安装、启动脚本的本地管理工作区 | 脚本可创建环境、分配端口、运行常驻服务 | 可由管理器或脚本单独停止服务，适合多步工作流 |
| 手敲终端 | 启动命令和浏览器 | 自己选择环境、端口和进程管理方式 | 自己停止命令并检查子进程 |

## 运行自己的项目

将构建产物所在目录加入 `PATH` 后，可以在仓库根目录先检查样例，再直接试运行。

```sh
srcstart doctor
srcstart inspect fixtures/py-http-tool
srcstart run fixtures/py-http-tool
```

`inspect` 只读取文件。SrcStart 可识别 Streamlit、Gradio、FastAPI、Flask、PEP 723、Vite、Next.js、Astro、Node.js 服务脚本和静态网站。要自定义启动命令，在项目根目录放置 [配置文件](docs/ARCHITECTURE.md) `srcstart.toml`，让服务监听传入的 `HOST` 和 `PORT`。

```toml
name = "本地仪表盘"
command = ["node", "server.mjs", "--port", "{PORT}"]
healthcheck_path = "/"
```

| 操作 | 命令 |
| --- | --- |
| 安装本地项目或配方 | `srcstart install ./my-tool` 或 `srcstart install recipe:csv-lens` |
| 安装 Git 仓库 | `srcstart install https://github.com/owner/repo`，替换成实际地址 |
| 查应用 ID，更新托管仓库 | `srcstart list`，再执行 `srcstart update <id>` |
| 在终端运行，在另一终端停止 | `srcstart serve ./my-tool`，再执行 `srcstart stop <id>` |
| 排查启动失败 | `srcstart logs <id>`，或修复后在 **Error Doctor** 点 **Retry** |
| 在 Mac 上导出含源码的应用 | `srcstart pack ./my-tool -o MyTool.zip` |
| 移除启动器和托管环境 | `srcstart uninstall <id>` |
| 同时清除应用数据、网页存储和日志 | `srcstart uninstall <id> --purge-data` |

<details>
<summary>查看 Auto-Doctor 对工具、WebView、回环网络和磁盘的检查结果</summary>

![实录结束后在 Studio 打开的 Auto-Doctor](docs/media/auto-doctor.png)

</details>

## 设计取舍（诚实说明）

- **体积来自复用系统组件。** 窗口使用系统 WebView。普通脚本需要 Python，托管 Python 项目用 `uv` 准备环境，Node 项目需要运行时和包管理器。首次运行可能要下载依赖。静态网站由运行器直接提供服务。
- **离线重启需要完整的虚拟环境。** 框架、`requirements.txt`、`pyproject.toml` 和 `uv.lock` 不变时，运行器直接复用已准备好的环境，跳过 uv。PEP 723 使用 uv 自己的脚本缓存。应用自身的联网需求仍由项目决定。
- **换端口会改变网页存储来源。** 每个应用 ID 有固定的首选回环端口。端口被占用时会顺延，原地址的网页存储不会自动跟过去。重要文件可保存在 `SRCSTART_DATA_DIR`。
- **本地安装引用原项目。** 移动源码后需要重新安装。Mac 便携包内含源码和运行器，分享前请检查内容。接收方仍需准备运行时。当前 Mac 构建使用临时签名，未做 Apple 公证。
- **只运行信任的代码。** 依赖隔离不会限制项目权限。项目命令和安装脚本以当前用户身份执行。关窗时回收受管进程组或 Windows Job，主动脱离管理的进程可能继续运行。
- **卸载默认保留数据。** 更新或卸载前先关窗。托管仓库有本地修改时，替换和删除会暂停。原始本地项目保留。可用 `SRCSTART_HOME` 和 `SRCSTART_APPS_DIR` 修改默认数据目录 `~/.srcstart` 和启动器目录。macOS 还会单独管理各应用的 WebKit 存储。

## macOS 实测

本机安装时间包含签名，首次下载依赖和启动耗时另计。原生启动页的冷启动耗时仍高于目标。[验收记录](docs/ROADMAP.md)包含冷启动、真实框架测试和各平台进度。Windows 原生运行仍需在 Windows 主机上确认。

<!-- measured:start -->
2026-12-22 · macOS 27.3 · arm64 · release · [原始测量记录](docs/benchmarks/m5.5-macos-arm64.json)

| 测量项目 | 实测结果 |
| --- | ---: |
| `srcstart` 含 Studio | 5.010 MB |
| `srcstart-runner` | 2.377 MB |
| 静态页面空闲时的运行器 RSS | 88.7 MiB |
| 进程入口到原生启动页绘制 | 188.0 ms |
| 进程入口到 WebKit 的 HTML 首帧 | 562.2 ms |
| 静态应用重启后的地址 | `http://127.0.0.1:43334/` |
| 签名安装 · `static-hello` | 99.2 ms |
| 签名安装 · `py-http-tool` | 97.4 ms |
| 签名安装 · `py-uv-pep723` | 95.5 ms |
| 签名安装 · `node-web-tool` | 97.8 ms |
| 关窗到运行器退出 · `py-http-tool` | 524.1 ms |
| 关窗到运行器退出 · `py-uv-pep723` | 491.8 ms |
| 关窗到运行器退出 · `node-web-tool` | 189.8 ms |

验收窗口在桌面下方运行，不抢占焦点。每个本地样例签名安装 3 次，取中位数。静态页面加载后、截图前，用 `ps` 采集运行器 RSS 5 次，取中位数，不含独立 WebKit 进程。每次关窗后都复查了进程和监听端口。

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

## 复核

在 macOS 上准备 Xcode 命令行工具、Rust、Git、Python、uv、Node.js 和 npm。原生窗口检查需要图形会话。若本机没有 actionlint，打包检查会下载并核对校验值。最终验收还需 Python 包 `markdown-it-py` 和 `Pillow`。

- `scripts/verify-background.sh` 检查 Rust 工作区、签名安装、离线复用、端口冲突和进程回收，全程不开窗口。
- `scripts/verify-m5.5.sh` 还会在 Mac 桌面下方检查原生窗口、Studio 控件、存储、便携包和打包流程。设置 `SRCSTART_VERIFY_FRAMEWORKS=1` 可以实测 FastAPI、Flask 和 Vite。在 arm64 上加 `--record` 更新基准快照。
- `scripts/verify-m6.sh` 核对干净工作区、链接、实录和原生窗口生命周期。[实录复现步骤](docs/LAUNCH_NOTES.md#reproducing-the-recording)列出了录制工具。

[架构](docs/ARCHITECTURE.md) · [路线图与证据](docs/ROADMAP.md) · [项目技能](skills/srcstart/SKILL.md) · [MIT](Cargo.toml)
