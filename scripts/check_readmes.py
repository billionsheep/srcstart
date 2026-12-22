"""Reproduce the published tables from dated raw samples. Never rewrite them in CI."""
import argparse
import json
import re
import statistics
from pathlib import Path
from urllib.parse import unquote, urlsplit
from system_checks import preferred, root

snapshot = Path("docs/benchmarks/m5.5-macos-arm64.json")
start = "<!-- measured:start -->"
end = "<!-- measured:end -->"


def render(data, zh):
    def label(en, cn):
        return cn if zh else en

    installs = data["install_ms"]
    size = data["bytes"]
    rss = statistics.median(data["idle_rss_kib"]) / 1024
    rows = [
        ("`srcstart` " + label("with Studio", "含 Studio"), f'{size["srcstart"] / 1e6:.3f} MB'),
        ("`srcstart-runner`", f'{size["srcstart-runner"] / 1e6:.3f} MB'),
        (label("Idle runner RSS", "静态页面空闲时的运行器 RSS"), f"{rss:.1f} MiB"),
        (label("Entry to native splash draw", "进程入口到原生启动页绘制"), f'{data["native_ms"]:.1f} ms'),
        (label("Entry to first HTML frame in WebKit", "进程入口到 WebKit 的 HTML 首帧"), f'{data["html_ms"]:.1f} ms'),
        (label("Static origin after restart", "静态应用重启后的地址"), f'`http://127.0.0.1:{data["sticky_port"]}/`'),
    ]
    rows.extend((label("Signed install", "签名安装") + f" · `{name}`", f"{statistics.median(ms):.1f} ms")
                for name, ms in installs.items())
    rows.extend((label("Close to runner exit", "关窗到运行器退出") + f" · `{name}`", f"{ms:.1f} ms")
                for name, ms in data["close_ms"].items())
    platform = f'{data["date"]} · macOS {data["macos"]} · {data["arch"]} · release'
    header = label("| Measurement | Result |", "| 测量项目 | 实测结果 |")
    table = [header, "| --- | ---: |"] + [f"| {key} | {value} |" for key, value in rows]
    n = len(next(iter(installs.values())))
    k = len(data["idle_rss_kib"])
    method = label(
        f"Test windows ran below the desktop without taking focus. Install times are medians of {n} local runs per fixture, including signing. "
        f"Idle RSS is the median of {k} `ps` samples of the static app’s runner before screenshot capture. "
        "Separate WebKit processes are excluded. Each close was followed by process and listener checks.",
        f"验收窗口在桌面下方运行，不抢占焦点。每个本地样例签名安装 {n} 次，取中位数。静态页面加载后、截图前，用 `ps` 采集运行器 RSS "
        f"{k} 次，取中位数，不含独立 WebKit 进程。每次关窗后都复查了进程和监听端口。")
    link = label("Raw measurements", "原始测量记录")
    transcript = ["```text", "$ srcstart --version", data["version"], "$ srcstart recipes",
                  *data["recipes"], "```"]
    return "\n".join([start, f"{platform} · [{link}]({snapshot})", "", *table, "", method, "",
                      *transcript, end])


def validate(data):
    assert set(data["install_ms"]) == {"static-hello", "py-http-tool", "py-uv-pep723", "node-web-tool"}
    for samples in data["install_ms"].values():
        assert len(samples) == 3 and all(0 < ms < 2000 for ms in samples)
    assert data["sticky_port"] == preferred("static-hello")
    assert len(data["idle_rss_kib"]) == 5 and min(data["idle_rss_kib"]) > 0
    assert min(data["bytes"].values()) > 0
    assert 0 < data["native_ms"] <= data["html_ms"]
    assert set(data["close_ms"]) == set(data["install_ms"]) - {"static-hello"}
    assert min(data["close_ms"].values()) > 0


def recording_claims(zh):
    proof = json.loads(Path("docs/media/demo.json").read_text())
    rows = proof["observations"]
    seconds, remainder = divmod(proof["gif"]["duration_ms"], 1000)
    assert seconds > 0 and not remainder
    live = max(len(row["pids"]) for row in rows)
    bound = max(len(row["listeners"]) for row in rows)
    assert live >= 2 and bound == 1 and rows[-1]["pids"] == rows[-1]["listeners"] == []
    if zh:
        return (f"**macOS 真机实录，{seconds} 秒一镜到底。**",
                f"关窗后，{live} 个受管进程和 {bound} 个监听端口全部归零。")
    return (f"**One take on macOS, {seconds} seconds.**",
            f"On close, {live} processes and {bound} listener dropped to 0.")


def check_docs(record=False):
    actual = json.loads((root / "measurements.json").read_text())
    validate(actual)
    if record:
        assert actual["arch"] == "arm64", "record the published snapshot on Apple silicon"
        snapshot.parent.mkdir(parents=True, exist_ok=True)
        snapshot.write_text(json.dumps(actual, indent=2, ensure_ascii=False) + "\n")
    saved = json.loads(snapshot.read_text())
    validate(saved)
    for key in ("version", "recipes", "sticky_port"):
        assert actual[key] == saved[key], f"update the dated evidence for {key}"
    for path in [Path("README.md"), Path("README.zh-CN.md")]:
        text = path.read_text()
        assert text.count(start) == text.count(end) == 1
        before, rest = text.split(start)
        _, after = rest.split(end)
        zh = path.name != "README.md"
        reference = render(saved, zh)
        if record:
            path.write_text(before + reference + after)
        assert reference in path.read_text(), f"benchmark or CLI transcript mismatch in {path}"
        heading = "设计取舍（诚实说明）" if zh else "Design Tradeoffs (Honest Notes)"
        for item in ("## " + heading, "docs/media/demo.gif", "docs/media/auto-doctor.png",
                     "[Pake]", "[Pinokio]", "手敲终端" if zh else "Terminal",
                     "srcstart-macos-arm64.dmg", "srcstart-macos-x86_64.dmg",
                     "srcstart-windows-x86_64-setup.exe", "srcstart-linux-x86_64.AppImage"):
            assert item in before, f"{path} is missing {item}"
        prose = re.sub(r'\]\([^)]+\)', ']', before + after)
        for claim in recording_claims(zh):
            assert prose.count(claim) == 1, f"{path} must match the recording: {claim}"
            prose = prose.replace(claim, "")
        # Protocol names, architecture identifiers and local paths are not measurements.
        for name in ("WebView2", "WebKitGTK 4.1", "PEP 723", "127.0.0.1", "x86_64",
                     "arm64", "scripts/verify-m5.5.sh", "scripts/verify-m5.sh", "scripts/verify-m6.sh",
                     "SRCSTART_VERIFY_FRAMEWORKS=1"):
            prose = prose.replace(name, "")
        assert not re.search(r"\d", prose), f"untracked numeric claim in {path}"
        for link in re.findall(r'\]\(([^)]+)\)', path.read_text()):
            target = urlsplit(link)
            if not target.scheme and target.path:
                assert Path(unquote(target.path)).exists(), link
        print(f"{path} matches the recording, {saved['date']} measurements and live CLI output")
    print("Fresh measurements:", root / "measurements.json")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--record", action="store_true")
    check_docs(parser.parse_args().record)
