"""Desktop gate on Windows and Linux. Use OS window controls to close a real WebView."""
import json
import os
import socket
import subprocess as sp
import sys
import time
from system_checks import (
    apps, assert_gone, bin_dir, fixtures, home, preferred, request, root,
    state, state_path, wait_for,
)

windows = sys.platform == "win32"
assert windows or sys.platform == "linux"
suffix = ".exe" if windows else ""
cli = bin_dir / ("srcstart" + suffix)
name = "py-http-tool"
probe = root / "native"
worker = root / "worker.pid"


def capture_close(owner):
    image = root / "window.png"
    if windows:
        sp.run(["powershell", "-NoProfile", "-File", "scripts/check_windows.ps1",
                "-OwnerId", str(owner), "-Screenshot", image], check=True, timeout=30)
    else:
        listing = sp.check_output(["wmctrl", "-lp"], text=True)
        hwnd = next(line.split()[0] for line in listing.splitlines()
                    if line.split()[2] == str(owner) and name in line)
        sp.run(["import", "-window", hwnd, image], check=True, timeout=10)
        deviation = float(sp.check_output(["convert", image, "-shave", "32x48", "-colorspace",
                                           "Gray", "-format", "%[fx:standard_deviation]", "info:"]))
        assert deviation > 0.01, deviation
        print(f"Window {hwnd} visible, pixel deviation {deviation:.3f}")
        sp.run(["wmctrl", "-ic", hwnd], check=True)
    assert image.stat().st_size > 1024


def verify_shutdown(rec, app_id, *workers):
    pids = [rec["owner_pid"], rec["pid"], *workers]
    port = rec["port"]
    if windows:
        ids = ",".join(map(str, pids))
        check = (f"if (Get-Process -Id {ids} -ErrorAction SilentlyContinue) {{exit 1}}; "
                 f"if (Get-NetTCPConnection -State Listen -LocalPort {port} "
                 "-ErrorAction SilentlyContinue) {exit 2}")
        sp.run(["powershell", "-NoProfile", "-Command", check], check=True)
        with socket.socket() as client:
            assert client.connect_ex(("127.0.0.1", port)) != 0
    else:
        assert_gone(pids, port, rec["pgid"])
    assert not state_path(app_id).exists()
    print(f"{app_id}: managed PIDs {pids} and loopback listener {port} gone")


def window_test():
    sp.run([cli, "install", fixtures / name], check=True)
    launch = apps / (name + ".lnk" if windows else f"srcstart-{name}.desktop")
    payload = home / "bundles" / name
    runner = payload / ("srcstart-runner" + suffix)
    assert launch.is_file() and not (apps / (name + ".cmd")).exists()
    assert (payload / ("AppIcon.ico" if windows else "AppIcon.png")).stat().st_size > 0
    if windows:
        argv = ["powershell", "-NoProfile", "-File", "scripts/check_shortcut.ps1",
                "-Shortcut", launch, "-Bundle", payload]
    else:
        assert str(runner) in launch.read_text()
        sp.run(["desktop-file-validate", launch], check=True)
        argv = [runner, "--smoke-hold-ms", "60000"]
    primary = preferred(name)
    with socket.socket() as busy:
        busy.bind(("127.0.0.1", primary))
        busy.listen()
        proc = sp.Popen(argv, env=dict(os.environ, WORKER_PID_FILE=str(worker),
                                        SRCSTART_SMOKE_DIR=str(probe)))
        try:
            def loaded():
                traces = (probe / "trace.jsonl").read_text().splitlines()
                return any(json.loads(e)["event"] == "loaded" and
                           json.loads(e)["data"].startswith("http://127.0.0.1:") for e in traces)
            wait_for(loaded, seconds=35, proc=proc)
            rec = state(name)
            assert rec["port"] == primary + 1 and (windows or rec["owner_pid"] == proc.pid)
            assert request(rec["port"])[0] == 200
            pid = wait_for(lambda: int(worker.read_text() or "0"), proc=proc)
            assert pid != rec["pid"]
            (probe / "action").write_text("capture counter")
            page = wait_for(lambda: json.loads((probe / "counter.json").read_text()), proc=proc)
            assert page["title"] == "Python Counter" and "Count a little." in page["body"], page
            assert page["url"] == f'http://127.0.0.1:{rec["port"]}/' and not page["errors"]
            time.sleep(0.5)
            capture_close(rec["owner_pid"])
            assert proc.wait(timeout=6) == 0
            verify_shutdown(rec, name, pid)
        finally:
            if proc.poll() is None:
                sp.run([cli, "stop", name], timeout=7)
                try:
                    proc.wait(timeout=6)
                except sp.TimeoutExpired:
                    proc.kill()
                    proc.wait()
    if windows:
        # A changed shortcut belongs to the user. Refuse to discard it.
        original = launch.read_bytes()
        tamper = ("$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:TEST_LNK); "
                  "$link.Arguments = '--changed'; $link.Save()")
        sp.run(["powershell", "-NoProfile", "-Command", tamper], check=True,
               env=dict(os.environ, TEST_LNK=str(launch)))
        changed = sp.run([cli, "uninstall", name], capture_output=True, timeout=10)
        assert changed.returncode and b"launcher arguments changed" in changed.stderr, changed
        assert launch.is_file() and runner.is_file()
        launch.write_bytes(original)
    sp.run([cli, "uninstall", name, "--purge-data"], check=True)
    assert not launch.exists() and not payload.exists()
    assert not any(p.is_file() for p in home.rglob("*"))


def windows_node():
    # Resolve npm.cmd from PATH and put its actual Node subprocess in the same job.
    project = "node-web-tool"
    sp.run([cli, "install", fixtures / project], check=True)
    owner = sp.Popen([cli, "serve", fixtures / project])
    try:
        def serving():
            rec = state(project)
            status, body = request(rec["port"])
            return rec if status == 200 and b"Node UUID" in body else None
        rec = wait_for(serving, seconds=25, proc=owner)
        assert rec["owner_pid"] == owner.pid
        lookup = f'(Get-NetTCPConnection -State Listen -LocalPort {rec["port"]}).OwningProcess'
        node_pid = int(sp.check_output(["powershell", "-NoProfile", "-Command", lookup]))
        sp.run([cli, "stop", project], check=True, timeout=8)
        assert owner.wait(timeout=5) == 0
        verify_shutdown(rec, project, node_pid)
    finally:
        if owner.poll() is None:
            owner.kill()
            owner.wait()
    sp.run([cli, "uninstall", project, "--purge-data"], check=True)


manager = None
try:
    if not windows:
        manager = sp.Popen(["openbox", "--sm-disable"])
        wait_for(lambda: sp.run(["wmctrl", "-m"], capture_output=True).returncode == 0, proc=manager)
    window_test()
    if windows:
        windows_node()
finally:
    if manager is not None:
        manager.terminate()
        manager.wait(timeout=5)
