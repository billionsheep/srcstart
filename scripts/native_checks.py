"""Drive a real native process, check the live DOM, pixels, and WindowServer."""
import json
import os
import subprocess as sp
import time
from pathlib import Path
from system_checks import (
    apps, assert_gone, cli, fixtures, group_members, home, request, root,
    state, state_path, wait_for,
)


def build_observer():
    sp.run(["clang", "-fobjc-arc", "-framework", "Cocoa", "-framework", "CoreGraphics",
            "scripts/check_window.m", "-o", root / "check-window"], check=True)


def install(name):
    sp.run([cli, "install", fixtures / name], check=True)
    bundle = apps / f"{name}.app"
    sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    return bundle / "Contents/MacOS/srcstart-runner"


def direct_children(pid):
    result = sp.run(["pgrep", "-P", str(pid)], capture_output=True)
    assert result.returncode in (0, 1)
    return list(map(int, result.stdout.split()))


class Window:
    def __init__(self, label, args, cwd=None, **env):
        self.folder = root / label
        self.folder.mkdir()
        self.log = self.folder / "runner.log"
        with self.log.open("wb") as log:
            self.proc = sp.Popen(args, cwd=cwd, stdout=log, stderr=sp.STDOUT,
                                 env=dict(os.environ, SRCSTART_SMOKE_DIR=str(self.folder), **env))

    def __enter__(self):
        try:
            self.native = self.event("native")
            assert self.native["data"]["visible"]
            return self
        except BaseException:
            self.abort()
            raise

    def trace(self):
        raw = (self.folder / "trace.jsonl").read_text()
        return [json.loads(line) for line in raw.splitlines() if line.endswith("}")]

    def event(self, name, count=1, timeout=12):
        def check():
            events = [e for e in self.trace() if e["event"] == name]
            return events[count - 1] if len(events) >= count else None
        return wait_for(check, seconds=timeout, proc=self.proc)

    def send(self, text):
        action = self.folder / "action"
        wait_for(lambda: not action.exists(), proc=self.proc)
        tmp = action.with_suffix(".tmp")
        tmp.write_text(text)
        tmp.replace(action)

    def capture(self, name):
        self.send("capture " + name)
        data = wait_for(lambda: json.loads((self.folder / f"{name}.json").read_text()), proc=self.proc)
        image = self.folder / f"{name}.png"
        wait_for(image.exists, proc=self.proc)
        assert data["width"] and data["height"] and data["body"].strip(), data
        assert not data["errors"], data
        sp.run([root / "check-window", str(self.proc.pid), str(self.native["data"]["number"]), image],
               check=True, timeout=4)
        print(f'{name}: {data["title"]} {data["url"]}')
        return data

    def wait_loaded(self, app_id):
        healthy = self.event("healthy")["data"]
        rec = state(app_id)
        assert rec["owner_pid"] == self.proc.pid
        assert healthy == f'http://127.0.0.1:{rec["port"]}/'
        assert request(rec["port"])[0] == 200
        wait_for(lambda: any(e["event"] == "loaded" and e["data"] == healthy for e in self.trace()),
                 proc=self.proc)
        return healthy

    def rendered(self, app_id, title, name="page"):
        healthy = self.wait_loaded(app_id)
        for attempt in range(4):
            time.sleep(0.15)
            page = self.capture(name if attempt == 0 else name + str(attempt))
            if page["url"] == healthy and page["title"] == title:
                return page
        raise AssertionError(page)

    def close(self, app_id=None, action="close"):
        pids = direct_children(self.proc.pid)
        record = state(app_id) if app_id and state_path(app_id).exists() else None
        if record:
            pids += group_members(record["pgid"])
        start = time.perf_counter()
        self.send(action)
        assert self.proc.wait(timeout=6) == 0, self.log.read_text()
        elapsed = (time.perf_counter() - start) * 1000
        events = self.trace()
        if action.startswith("cmd-"):
            assert any(e["event"] == action and e["data"] for e in events), events
        assert [e["event"] for e in events][-2:] == ["closing", "reaped"], events
        assert "panicked" not in self.log.read_text()
        if record:
            assert not state_path(app_id).exists()
            assert_gone(pids + [self.proc.pid], record["port"], record["pgid"])
        else:
            for pid in pids + [self.proc.pid]:
                assert sp.run(["ps", "-p", str(pid)], capture_output=True).returncode == 1
        print(f'{action}: window {self.proc.pid}, children {sorted(set(pids))} gone, {elapsed:.1f} ms to exit')
        return elapsed

    def abort(self):
        if self.proc.poll() is None:
            self.send("close")
            try:
                self.proc.wait(timeout=3)
            except sp.TimeoutExpired:
                self.proc.terminate()
                self.proc.wait(timeout=3)
        print(self.log.read_text(errors="replace")[-1800:])
        if (self.folder / "trace.jsonl").exists():
            print((self.folder / "trace.jsonl").read_text()[-1600:])

    def __exit__(self, kind, value, traceback):
        if kind or self.proc.poll() is None:
            self.abort()
