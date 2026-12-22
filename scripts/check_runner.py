import shutil
import subprocess as sp
import time
from native_checks import Window, build_observer, install
from system_checks import (
    assert_gone, cli, fixtures, group_members, home, preferred, root, state, state_path, wait_for,
)

build_observer()
name = "py-http-tool"
runner = install(name)
worker = root / "worker.pid"
with Window("counter", [runner], BOOT_DELAY="1.4", WORKER_PID_FILE=str(worker)) as win:
    splash_ms = win.event("splash")["ms"]
    native_ms = win.native["ms"]
    draw_ms = native_ms - win.event("window")["ms"]
    print(f"main → native {native_ms:.1f} ms, window built → displayed {draw_ms:.1f} ms, "
          f"main → HTML animation frame {splash_ms:.1f} ms")
    assert 0 <= draw_ms < 80, draw_ms
    if native_ms >= 80:
        print("Performance target missed: cold startup to visible native frame exceeds 80 ms")
    splash = win.capture("splash")
    assert splash["title"] == "Starting" and name in splash["body"]
    assert "Waiting for HTTP" in splash["body"]
    assert set(win.event("menu")["data"]) == set("qrwcva")
    page = win.rendered(name, "Python Counter")
    assert "Count a little." in page["body"]
    record = state(name)
    child = int(worker.read_text())
    assert child in group_members(record["pgid"])
    loaded = sum(e["event"] == "loaded" for e in win.trace())
    win.send("cmd-r")
    assert win.event("cmd-r")["data"]
    win.event("loaded", loaded + 1)
    assert win.capture("reloaded")["title"] == "Python Counter"
    assert win.close(name, "cmd-w") < 2000
    assert_gone([child, record["pid"]], record["port"], record["pgid"])

with Window("cancel", [runner], BOOT_DELAY="30", WORKER_PID_FILE=str(root / "cancel.pid")) as win:
    win.event("splash")
    pid = wait_for(lambda: int((root / "cancel.pid").read_text() or "0"))
    record = state(name)
    win.close(name)
    assert_gone([pid, record["pid"]], record["port"], record["pgid"])
sp.run([cli,"uninstall",name],check=True)

broken = "broken-crash"
project = root / broken
shutil.copytree(fixtures / broken, project)
with Window("doctor", [cli, "run", project]) as win:
    win.event("diagnosis")
    time.sleep(0.1)
    page = win.capture("error")
    assert page["title"] == "Error Doctor"
    for text in ["Traceback", "DEMO_API_KEY", "Set the API key", "Retry", "Copy diagnostic"]:
        assert text in page["body"], page
    assert not state_path(broken).exists()
    assert_gone([], preferred(broken))
    win.send("doctor")
    time.sleep(0.4)
    checks = win.capture("checks")
    assert all(name in checks["body"] for name in ("webview", "loopback", "disk"))
    shutil.copyfile(fixtures / name / "app.py", project / "app.py")
    win.send("retry")
    win.rendered(broken, "Python Counter", "recovered")
    win.close(broken, "cmd-q")
assert not list((home / "run").iterdir())
