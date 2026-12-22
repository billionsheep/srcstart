"""A tiny Python web tool, with an optional worker for process-tree tests."""
import os
import subprocess
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PAGE = b"""<!doctype html><meta charset="utf-8"><title>Python Counter</title>
<style>body{background:#172e33;color:#def8ef;font:20px system-ui;margin:12%}
h1{font-size:54px}button{background:#a6f2cc;padding:14px 28px;font:inherit;border:0;
border-radius:10px;color:#163b31}output{margin-left:24px;font-size:36px}</style>
<p>PYTHON / HTTP</p><h1>Count a little.</h1>
<button onclick="document.querySelector('output').value++">Add one</button><output>0</output>"""


class Counter(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(PAGE)))
        self.end_headers()
        self.wfile.write(PAGE)


if __name__ == "__main__":
    if os.getenv("WORKER_PID_FILE"):
        worker = subprocess.Popen([sys.executable, "-c", """
import os, signal, time
if os.getenv("IGNORE_TERM"):
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
with open(os.environ["WORKER_PID_FILE"], "w") as f:
    f.write(str(os.getpid()))
time.sleep(300)
"""])
    time.sleep(float(os.getenv("BOOT_DELAY", "0")))
    ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Counter).serve_forever()
