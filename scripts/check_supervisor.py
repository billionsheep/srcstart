"""Real process groups, busy ports, startup errors, isolation, and stale ownership."""
import contextlib
import json
import os
import shutil
import signal
import socket
import subprocess as sp
import time

from system_checks import (
    assert_gone, cli, fixtures, group_members, home, preferred, request, root,
    state, state_path, wait_for,
)


def check_doctor():
    def checks(**kwargs):
        result = sp.check_output([cli, "doctor", "--json"], **kwargs)
        return {c["name"]: c for c in json.loads(result)}
    healthy = checks()
    assert all(c["ok"] for c in healthy.values()), healthy
    path = root / "doctor-path"
    path.mkdir()
    for name in ("node", "git", "sips", "iconutil"):
        (path / name).symlink_to(shutil.which(name))
    fault = checks(env=dict(os.environ, PATH=str(path)))
    assert [name for name, check in fault.items() if not check["ok"]] == ["uv"], fault
    assert "uv" in sp.check_output([cli, "doctor"], text=True)
    print(f"doctor: {len(healthy)} healthy, uv removed from PATH → only uv missing")


@contextlib.contextmanager
def serving(folder, expected, **env):
    app_id = folder.name
    out = root / (app_id + ".txt")
    with out.open("wb") as log:
        proc = sp.Popen([cli, "serve", folder], env=dict(os.environ, **env),
                        stdout=log, stderr=log)
        try:
            def ready():
                record = state(app_id)
                if record["owner_pid"] != proc.pid or b"Ready" not in out.read_bytes():
                    return False
                status, body = request(record["port"])
                return record if status == 200 and expected in body else None
            record = wait_for(ready, proc=proc)
            assert record["pid"] == proc.pid or os.getpgid(record["pid"]) == record["pid"]
            yield proc, record
        except BaseException:
            print(out.read_text(errors="replace")[-3000:])
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)


def stop(app_id, proc, record, limit=2):
    group = record["pgid"]
    members = group_members(group)
    children = sp.run(["pgrep","-P",str(proc.pid)],capture_output=True)
    direct = list(map(int, children.stdout.split()))
    start = time.perf_counter()
    sp.run([cli, "stop", app_id], check=True, timeout=limit, capture_output=True)
    assert proc.wait(timeout=limit) == 0
    assert_gone([proc.pid] + members + direct, record["port"], group)
    elapsed = (time.perf_counter() - start) * 1000
    assert elapsed < limit * 1000, elapsed
    assert not state_path(app_id).exists()
    print(f'{app_id}: HTTP 200 port {record["port"]}, pids {members} gone in {elapsed:.1f} ms, lsof empty')


def tree_test():
    app_id = "py-http-tool"
    project = fixtures / app_id
    primary = preferred(app_id)
    with socket.socket() as blocker:
        blocker.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        blocker.bind(("127.0.0.1", primary))
        blocker.listen()
        worker = root / "worker.pid"
        with serving(project, b"Python Counter", WORKER_PID_FILE=str(worker), IGNORE_TERM="1") as (proc, rec):
            assert rec["port"] == primary + 1
            pid = wait_for(lambda: int(worker.read_text() or "0"))
            assert pid in group_members(rec["pgid"]) and pid != rec["pid"]
            assert int(sp.check_output(["ps", "-p", str(pid), "-o", "ppid="])) == rec["pid"]
            assert b"already running" in sp.run([cli,"serve",project], capture_output=True, timeout=3).stderr
            print(f'collision {primary} → {rec["port"]}, parent {rec["pid"]}, TERM-resistant child {pid}')
            stop(app_id, proc, rec)
            assert blocker.getsockname()[1] == primary
    with serving(project, b"Python Counter") as (proc, rec):
        assert rec["port"] == primary
        stop(app_id, proc, rec)


def crash_test(kill_guard=False):
    app_id = "py-http-tool"
    worker = root / f"stale-worker-{kill_guard}.pid"
    with serving(fixtures / app_id, b"Python Counter", WORKER_PID_FILE=str(worker)) as (owner, old):
        child = wait_for(lambda: int(worker.read_text() or "0"))
        assert old["identity"]
        assert child in group_members(old["pgid"])
        direct = set(map(int, sp.check_output(["pgrep","-P",str(owner.pid)]).split()))
        guard, = direct - {old["pid"]}
        try:
            if kill_guard:
                os.kill(guard, signal.SIGKILL)
            owner.kill()
            owner.wait(timeout=1)
            if kill_guard:
                assert child in group_members(old["pgid"])
            else:
                wait_for(lambda: not group_members(old["pgid"]), seconds=2)
                assert_gone([guard, old["pid"], child], old["port"], old["pgid"])
                print(f'owner SIGKILL: independent guardian {guard} reaped {old["pgid"]} before restart')
            with serving(fixtures / app_id, b"Python Counter") as (new, record):
                assert record["port"] == old["port"] and record["pid"] != old["pid"]
                assert not group_members(old["pgid"])
                stop(app_id, new, record)
                assert_gone([old["pid"], child], old["port"], old["pgid"])
                if kill_guard:
                    print(f'stale owner + guardian: recovered {old["pgid"]} with matching executable and start time')
        finally:
            if child in group_members(old["pgid"]):
                os.killpg(old["pgid"], signal.SIGKILL)


def environments():
    for name, title in [("static-hello", b"Static Hello"), ("py-uv-pep723", b"PEP 723 Runtime"),
                        ("node-web-tool", b"Node UUID")]:
        with serving(fixtures / name, title) as (proc, record):
            if name == "static-hello":
                assert record["pgid"] == 0 and record["pid"] == proc.pid
                for path in ["/%2e%2e/py-http-tool/app.py", "/.env", "/missing.js"]:
                    assert request(record["port"], path)[0] == 404
            stop(name, proc, record)

    py = root / "isolated-python"
    shutil.copytree(fixtures / "py-http-tool", py)
    (py / "requirements.txt").write_text("# standard library only\n")
    app = py / "app.py"
    app.write_text("import sys\nprint('prefix',sys.prefix,flush=True)\n" + app.read_text())
    with serving(py, b"Python Counter") as (proc, rec):
        venv = home / "envs" / py.name / "venv"
        assert (venv / "pyvenv.cfg").is_file() and not (py / ".venv").exists()
        assert str(venv) in sp.check_output([cli, "logs", py.name], text=True)
        stop(py.name, proc, rec)

    node = root / "local-node"
    shutil.copytree(fixtures / "node-web-tool", node)
    pkg = node / "package.json"
    meta = json.loads(pkg.read_text())
    meta["dependencies"] = {"local-id": "file:local-id"}
    pkg.write_text(json.dumps(meta))
    dep = node / "local-id"
    dep.mkdir()
    (dep / "package.json").write_text(json.dumps({"name":"local-id", "version":"1.0.0", "main":"index.js"}))
    (dep / "index.js").write_text("module.exports = require('node:crypto');")
    server = node / "server.mjs"
    server.write_text(server.read_text().replace("import { randomUUID } from 'node:crypto';",
                                                "import local from 'local-id'; const {randomUUID} = local;"))
    with serving(node, b"Node UUID", npm_config_offline="true") as (proc, rec):
        assert (home / "envs" / node.name / "node/node_modules/local-id").exists()
        assert not (node / "node_modules").exists()
        stop(node.name, proc, rec)


def startup_failures():
    folder = root / "early-exit"
    folder.mkdir()
    (folder / "app.py").write_text("import sys\nprint('A'*600000)\nsys.exit('intentional startup failure')\n")
    result = sp.run([cli, "serve", folder], capture_output=True, timeout=8)
    assert result.returncode and b"intentional startup failure" in result.stderr
    assert (home / "logs/early-exit.log.1").stat().st_size <= 512 * 1024
    assert not state_path(folder.name).exists()
    print("early exit: stderr captured, logs rotated, no stale state")


if __name__ == "__main__":
    check_doctor()
    tree_test()
    crash_test()
    crash_test(kill_guard=True)
    environments()
    startup_failures()
    assert not list((home / "run").iterdir())
