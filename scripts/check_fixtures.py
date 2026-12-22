"""Exercise the sample projects with the actual interpreters and TCP sockets."""
import http.client
import os
import signal
import socket
import subprocess
import time

for folder, title, command in [
    ("static-hello", "Static Hello", ["python3", "-m", "http.server", "{port}", "--bind", "127.0.0.1"]),
    ("py-http-tool", "Python Counter", ["python3", "app.py"]),
    ("py-uv-pep723", "PEP 723 Runtime", ["uv", "run", "--offline", "main.py"]),
    ("node-web-tool", "Node UUID", ["node", "server.mjs"]),
]:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    proc = subprocess.Popen(
        [part.format(port=port) for part in command], cwd=f"fixtures/{folder}",
        start_new_session=True, env=dict(os.environ, PORT=str(port)),
    )
    try:
        deadline = time.monotonic() + 10
        while True:
            assert proc.poll() is None, (folder, proc.returncode)
            client = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
            try:
                client.request("GET", "/")
                response = client.getresponse()
                assert response.status == 200 and title in response.read().decode()
                break
            except ConnectionRefusedError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(0.03)
            finally:
                client.close()
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(timeout=2)
    for _ in range(50):
        try:
            os.killpg(proc.pid, 0)
        except ProcessLookupError:
            break
        time.sleep(0.02)
    else:
        raise AssertionError(f"live process group {proc.pid}")
    assert subprocess.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN"]).returncode == 1
    with socket.socket() as sock:
        assert sock.connect_ex(("127.0.0.1", port)) != 0
    print(f"{folder}: HTTP 200, pid {proc.pid} reaped, port {port} closed")
