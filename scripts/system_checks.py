"""Shared assertions against the OS, not against the supervisor's own report."""
import http.client
import json
import os
import socket
import subprocess as sp
import time
from pathlib import Path

root = Path(os.environ["TEST_ROOT"])
apps = Path(os.environ["SRCSTART_APPS_DIR"])
home = Path(os.environ["SRCSTART_HOME"])
bin_dir = Path(os.environ["CARGO_TARGET_DIR"]) / "release"
cli = bin_dir / "srcstart"
fixtures = Path.cwd() / "fixtures"
assert root in apps.parents and root in home.parents
assert ".srcstart-test-home" in root.parts


def wait_for(predicate, seconds=12, proc=None):
    deadline = time.perf_counter() + seconds
    while time.perf_counter() < deadline:
        if proc and proc.poll() is not None:
            raise RuntimeError(f"process {proc.pid} quit with {proc.returncode}")
        try:
            result = predicate()
            if result:
                return result
        except (FileNotFoundError, ConnectionError, json.JSONDecodeError, http.client.HTTPException):
            pass
        time.sleep(0.02)
    raise AssertionError(f"timeout waiting for {predicate}")


def state_path(app_id):
    return home / "run" / (app_id + ".json")


def state(app_id):
    return json.loads(state_path(app_id).read_text())


def request(port, path="/"):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
    try:
        conn.request("GET", path)
        response = conn.getresponse()
        return response.status, response.read()
    finally:
        conn.close()


def group_members(group):
    if not group:
        return []
    output = sp.check_output(["ps", "-axo", "pid=,pgid="], text=True)
    return [int(line.split()[0]) for line in output.splitlines() if int(line.split()[1]) == group]


def assert_gone(pids, port, group=0):
    for pid in set(pids):
        assert sp.run(["ps", "-p", str(pid), "-o", "pid="], capture_output=True).returncode == 1, pid
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            pass
        else:
            raise AssertionError(f"pid {pid} still alive")
    assert not group_members(group), group
    result = sp.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN"], capture_output=True)
    assert result.returncode == 1 and not result.stdout and not result.stderr, result
    with socket.socket() as client:
        assert client.connect_ex(("127.0.0.1", port)) != 0


def preferred(app_id):
    value = 0x811c9dc5
    for byte in app_id.encode():
        value = (value ^ byte) * 0x01000193 & 0xffffffff
    return 43100 + value % 800
