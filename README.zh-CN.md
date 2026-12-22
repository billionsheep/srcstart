# SrcStart

[English](README.md) · [架构设计](docs/ARCHITECTURE.md) · [里程碑与当前进度](docs/ROADMAP.md)

**源码与本地项目的原生桌面运行器 —— 把任何 GitHub 仓库、Python/Node 目录或单文件脚本，一键变成 ~5 MB 的原生桌面软件。**

拖入一个项目文件夹、一个 `.py` / `.js` 脚本或一条 GitHub 链接，**SrcStart** 自动识别技术栈、提取或生成高清圆角图标，在系统中生成真正的原生桌面应用（macOS `~/Applications/<应用名>.app` 进 Dock 与聚焦搜索，Windows 生成独立桌面与开始菜单图标）。**点击图标即开独立无边框窗口，关掉窗口后台整棵进程树秒级回收、零残留。**

> **当前进度**：工程持续迭代中，分阶段真实系统级验收记录见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## 为什么做 SrcStart？

- [Pake](https://github.com/tw93/Pake) 解决了把**在线网页 URL** 打包成 5 MB 原生桌面窗口的问题，但它**不会自动拉起和托管本地 Python / Node 后端，也不会在关窗时回收进程**。
- [ApkStart](https://github.com/RoutineMiku/apkstart) 证明了用户真正想要的不是笨重的“环境管理器”，而是**双击/点击桌面原生图标即开独立窗口、底层运行时完全隐形**的直觉体验。

而在 AI Vibe Coding（Claude Code / Codex / Cursor）与本地开源工具爆发的今天，普通人运行一个本地工具或把自己刚写好的小工具发给不懂代码的朋友，依然卡在：**黑框终端配环境 → `7860`/`3000` 端口冲突 → 浏览器几十个标签页找不到 `localhost` → 关了网页忘了关终端，后台挂着一堆孤儿 Python/Node 进程狂吃内存。**

## 核心工程特性

1. **预编译 ~4 MB 原生运行桩（1.5 秒出应用，用户无需装 Rust 编译器）**：采用 `srcstart`（管理与 CLI）+ `srcstart-runner`（原生窗口与进程守护桩）双二进制架构，生成新桌面应用只需写入配置与高清 `.icns`/`.ico` 图标，瞬间完成。
2. **零配置识别 8+ 类主流本地项目**：原生识别 `Gradio`、`Streamlit`、`FastAPI`/`Uvicorn`、`Flask`、PEP 723 单文件 `.py` 脚本、`Vite`、`Next.js`、Node 服务、纯静态 HTML（零后台进程模式）及自定义 `srcstart.toml`。
3. **`uv` + Node 彻底环境隔离**：绝不污染系统全局 `pip`；Python 依赖统一隔离在独立环境目录并复用 `uv` 全局硬链接缓存，秒级创建且不浪费磁盘。
4. **黏性私有回环端口（Sticky Loopback Port）**：按应用 ID 哈希分配 `127.0.0.1:43100–43999` 固定优先端口（冲突自动顺延），既彻底避开 `3000`/`5173`/`7860`/`8501` 常见冲突，又保证每次重开应用时 `localStorage` 与登录态不丢失，且默认仅绑 `127.0.0.1` 绝不暴露局域网。
5. **进程组级零孤儿回收（Process-Group Reaper）**：macOS/Linux 采用 `setpgid` 进程组强回收，Windows 采用 `Job Object (KILL_ON_JOB_CLOSE)`；无论后端派生多少子进程或热重载 Worker，关闭窗口即刻全树清零。
6. **内置 `自动检测（Auto-Doctor）` 与启动屏平滑过渡**：点击图标 `< 80ms` 秒开原生启动态，健康检查就绪后无感切入应用界面；若启动报错，直接在窗口内展开可读诊断日志与一键修复指引。

## 设计取舍（诚实说明）

- **复用系统原生 WebView 而非内置 Chromium**：为了把每个桌面应用体积控制在 ~5 MB（而非 Electron 的 180 MB+），SrcStart 使用系统内置的 `WKWebView` / `WebView2` / `webkit2gtk`，极少数实验性浏览器特性可能与新版 Chrome 存在细微差异。
- **站在 `uv` 与 Node 肩膀上而非重造包管理器**：不捆绑动辄数 GB 的 Miniconda，所有运行时隔离与缓存均交由成熟的 `uv` 与本地 Node 工具链完成，并在 `srcstart doctor` 中提供透明自检与按需引导。

## 许可证

MIT
