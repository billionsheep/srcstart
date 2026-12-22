# GPT / Codex 持续执行启动指令（直接复制发送）

工作区已经完成 Git 初始化、旧原型归档（保留在 `_archive/` 与 `research/`，已写入 `.gitignore` 绝不污染提交历史）以及 M0–M6 工程规范锁定。

---

## 一、首次启动（或单次跑通全流程）复制这段给 GPT / Codex

```text
请打开并接手 /Users/moon/Workspace/projects/indie-lab。
先完整阅读 AGENTS.md、docs/ARCHITECTURE.md 和 docs/ROADMAP.md，严格遵守其中的工程红线（禁止假 Mock、禁止污染宿主机真实 ~/Applications、禁止在 M0-M5 完成前搞空壳宣发包装、禁止把编译产物和大体积二进制提交进 Git）。

请从 docs/ROADMAP.md 中第一个未完成的里程碑开始，按 M0 -> M1 -> M2 -> M3 -> M4 -> M5 的顺序持续扎实推进：
1. 每完成一个里程碑，必须编写并实际跑通对应的 scripts/verify-mX.sh 真实系统级验收脚本（真实进程树、真实端口冲突回退、真实 .app 签名校验、真实原生窗口渲染与关窗零孤儿进程核验）。
2. 将实测耗时、二进制体积、进程回收证据如实更新到 docs/ROADMAP.md 对应里程碑的 Evidence 栏。
3. 每通过一个里程碑，立刻检查 git status 确保无脏文件/大文件，执行一次干净的原子级 git commit（遵循 Conventional Commits），然后再继续推进下一个里程碑。
现在直接开始执行 M0。
```

---

## 二、如果某次会话中断，续跑下一棒只需发这一句

```text
读取 /Users/moon/Workspace/projects/indie-lab/AGENTS.md 与 docs/ROADMAP.md，核对 git log 最近一次提交与当前未完成的下一个里程碑，直接继续编码、跑通对应的 scripts/verify-mX.sh 硬门禁验收并完成原子 git commit。
```

---

## 三、随时多次上传到 GitHub 的最佳实践（由你本人控制远端）

1. **日常多次开发同步 / 备份**：先在 GitHub 建一个私有开发仓（如 `srcstart-dev`），绑定远端后，GPT 每提交完任意里程碑，你都可以随时多次 `git push` 同步代码与进度：
   ```bash
   cd /Users/moon/Workspace/projects/indie-lab
   git remote add origin git@github.com:<你的用户名>/srcstart-dev.git
   git push -u origin main
   ```
2. **正式冲榜首发细节**：GitHub 的新仓检索与部分趋势榜看的是仓库首次创建的 `created_at`（私有转公开仍沿用旧创建日期，会稀释首周日均 Star 增速）。建议在 **M0–M6 全部打磨完毕、15 秒实录 GIF 就绪当天**，新建一个全新的 Public 仓库 `srcstart` 一键推上去并同步首发渠道。
