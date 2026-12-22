"""Measure a new installation and verify persistent, relocated and broken apps."""
import datetime
import json
import platform
import statistics
import subprocess as sp
import time
from check_sources import portable, run, verify
from native_checks import Window, build_observer, install
from system_checks import (
    apps, assert_gone, cli, fixtures, group_members, home, preferred, root, state,
    state_path,
)

projects = {
    "static-hello": "Paper · Static Hello",
    "py-http-tool": "Python Counter",
    "py-uv-pep723": "PEP 723 Runtime",
    "node-web-tool": "Node UUID",
}


def check_empty():
    assert not run("list")
    assert not list(apps.iterdir())
    remaining = [p for p in home.rglob("*") if p.is_file() or p.is_symlink()]
    assert not remaining, remaining
    for folder in home.iterdir():
        assert not list(folder.iterdir()), folder


def purge(name):
    run("uninstall", name, "--purge-data")
    assert not (apps / f"{name}.app").exists()
    for folder in ("data", "envs", "web"):
        assert not (home / folder / name).exists()
    assert not state_path(name).exists()


def package():
    measurements = {}
    for name in projects:
        samples = []
        for trial in range(3):
            start = time.perf_counter()
            run("install", fixtures / name)
            ms = (time.perf_counter() - start) * 1000
            assert ms < 2000, (name, ms)
            samples.append(round(ms, 2))
            verify(apps / f"{name}.app")
            if trial < 2:
                purge(name)
        measurements[name] = samples
        print(f"{name}: signed install {samples} ms, median {statistics.median(samples)} ms")
    return measurements


def executable(name):
    return apps / f"{name}.app/Contents/MacOS/srcstart-runner"


def persistence():
    name = "static-hello"
    note = "persisted by SrcStart"
    origin = f"http://127.0.0.1:{preferred(name)}/"
    samples = []
    for step in ("write", "restart", "retained", "reinstall"):
        if step in ("retained", "reinstall"):
            install(name)
        with Window(step, [executable(name)], SRCSTART_TEST_PERSIST="1") as win:
            if step == "write":
                native = round(win.native["ms"], 2)
                html = round(win.event("splash")["ms"], 2)
            if step == "restart":
                # Sample before screenshot allocation. WebKit helpers have separate PIDs.
                win.wait_loaded(name)
                time.sleep(2)
                for _ in range(5):
                    rss = int(sp.check_output(["ps", "-o", "rss=", "-p", str(win.proc.pid)]))
                    assert rss > 0
                    samples.append(rss)
                    time.sleep(0.25)
            page = win.rendered(name, projects[name])
            assert page["url"] == origin
            assert page["note"] == (note if step in ("restart", "retained") else ""), page
            if step == "write":
                win.send("edit-note")
                edited = win.capture("edited")
                assert edited["note"] == note and "Saved locally" in edited["body"]
                # Leave the page idle between the last edit and close.
                time.sleep(1)
            win.close(name)
        marker = home / "web" / name / "wk-store"
        assert marker.stat().st_size == 16
        if step == "restart":
            run("uninstall", name)
            assert marker.is_file()
        if step in ("retained", "reinstall"):
            with Window("direct-" + step, [cli, "run", fixtures / name], SRCSTART_TEST_PERSIST="1") as win:
                page = win.rendered(name, projects[name])
                assert page["note"] == "", page
                if step == "retained":
                    win.send("edit-note")
                    assert win.capture("edited")["note"] == note
                    time.sleep(1)
                win.close(name)
            assert (marker.parent / "wk-direct").is_file()
            purge(name)
    print(f"{origin} note retained after restart and ordinary uninstall, both profiles empty after purge")
    print(f"runner-only idle RSS {samples} KiB, native {native} ms, HTML {html} ms")
    return dict(sticky_port=preferred(name), native_ms=native, html_ms=html, idle_rss_kib=samples)


def backends():
    times = {}
    for name, title in projects.items():
        if name == "static-hello":
            continue
        worker = root / "worker.pid"
        with Window(name, [executable(name)], WORKER_PID_FILE=str(worker)) as win:
            page = win.rendered(name, title)
            record = state(name)
            members = group_members(record["pgid"])
            assert record["pid"] in members
            if name == "py-http-tool":
                child = int(worker.read_text())
                assert child in members and child != record["pid"]
            assert f':{record["port"]}/' in page["url"]
            times[name] = round(win.close(name), 2)
            assert_gone(members, record["port"], record["pgid"])
        purge(name)
    return times


def crash():
    name = "broken-crash"
    with Window(name, [install(name)]) as win:
        win.event("diagnosis")
        page = win.capture("doctor")
        assert page["title"] == "Error Doctor"
        assert all(text in page["body"] for text in ("Traceback", "DEMO_API_KEY", "Retry"))
        assert not state_path(name).exists()
        win.close()
    assert_gone([], preferred(name))
    purge(name)


def main():
    assert not list(home.iterdir()) and not list(apps.iterdir())
    build_observer()
    evidence = {
        "date": datetime.date.today().isoformat(), "macos": platform.mac_ver()[0],
        "arch": sp.check_output(["lipo", "-archs", cli], text=True).strip(),
        "version": run("--version").strip(),
        "recipes": run("recipes").splitlines(),
        "bytes": {name: cli.with_name(name).stat().st_size for name in ("srcstart", "srcstart-runner")},
        "install_ms": package(),
    }
    evidence.update(persistence())
    evidence["close_ms"] = backends()
    crash()
    check_empty()
    portable(install_first=True)
    assert (home / "data/portable-counter/.ready").is_file()
    assert (home / "logs/portable-counter.log").is_file()
    assert (home / "web/portable-counter/wk-store").is_file()
    purge("portable-counter")
    assert (root / "original moved/app.py").is_file()
    verify(root / "clean launch/portable-counter.app")
    check_empty()
    print("Zero launchers, registrations, managed profiles, data, logs, environments and run files")
    (root / "measurements.json").write_text(json.dumps(evidence, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
