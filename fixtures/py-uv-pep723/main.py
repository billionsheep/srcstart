# /// script
# requires-python = ">=3.9"
# dependencies = []
# ///
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Runtime(BaseHTTPRequestHandler):
    def do_GET(self):
        page = f"""<!doctype html><title>PEP 723 Runtime</title>
        <style>body{{font:22px system-ui;background:#ede9fa;color:#391d69;margin:12%}}
        h1{{font-size:50px}}</style><p>UV / PEP 723</p>
        <h1>Python {sys.version.split()[0]}</h1><p>Listening on {self.server.server_port}</p>"""
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(page.encode())


ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Runtime).serve_forever()
