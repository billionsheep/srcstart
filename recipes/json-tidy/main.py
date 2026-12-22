# /// script
# requires-python = ">=3.9"
# dependencies = []
# ///
"""Strict local JSON formatting with a Python error location."""
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PAGE = """<!doctype html><html lang="en"><meta charset="utf-8"><title>JSON Tidy</title>
<style>
*{box-sizing:border-box}
body{margin:0;padding:32px 5%;display:flex;flex-direction:column;height:100vh;
background:#142032;color:#ecf2fe;font:15px/1.5 system-ui,sans-serif}
header,footer{display:flex;align-items:center;gap:12px}
h1{font-size:26px;letter-spacing:-.8px;margin:0 auto 0 0}
h1 span{font:600 23px monospace;color:#9fddca}
textarea{flex:1;padding:22px;resize:none;background:#0e1827;border:1px solid #35465e;
color:#c2e6ff;border-radius:12px;font:16px/1.6 ui-monospace,monospace;margin:22px 0}
button{border:0;padding:11px 16px;border-radius:9px;background:#263b56;color:inherit;font:600 14px system-ui;cursor:pointer}
#format{background:#a6e6d2;color:#123432}
footer{color:#adbed4;font-size:13px}#result{margin-left:auto;color:#a6e6d2}#result.error{color:#ffafa3}
</style><header><h1><span>{ }</span> JSON Tidy</h1><button id="compact">Minify</button>
<button id="format">Format JSON</button></header>
<textarea aria-label="JSON document" spellcheck="false">{"project":"SrcStart","runtimes":["Python","Node.js"],"local":true}</textarea>
<footer>Python · PEP 723 · localhost <span id="result" role="status">Ready</span></footer>
<script>
const editor=document.querySelector('textarea'),result=document.getElementById('result');
editor.oninput=()=>{result.className='';result.textContent='Edited'};
for(const button of document.querySelectorAll('button')){
  button.onclick=async()=>{
    const body=editor.value;
    try{
      const response=await fetch('/'+button.id,{method:'POST',body,headers:{'Content-Type':'application/json'}});
      const text=await response.text();
      if(body!==editor.value)return;
      if(!response.ok)throw new Error(text);
      editor.value=text; result.className=''; result.textContent='Valid JSON · '+text.length+' characters';
    }catch(error){result.className='error';result.textContent=error.message}
  };
}
</script></html>""".encode()


def reject(value):
    raise ValueError(f"Invalid JSON number: {value}")


class Tidy(BaseHTTPRequestHandler):
    def reply(self, code, content, kind="text/plain"):
        self.send_response(code)
        self.send_header("Content-Type", kind + "; charset=utf-8")
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(content)

    def do_GET(self):
        if self.path != "/":
            return self.send_error(404)
        self.reply(200, PAGE, "text/html")

    def do_POST(self):
        if self.path not in ("/format", "/compact") or self.headers.get_content_type() != "application/json":
            return self.send_error(400)
        try:
            size = int(self.headers.get("Content-Length", "-1"))
            if not 0 <= size <= 1_000_000:
                raise ValueError("Paste up to 1 MB of JSON.")
            data = json.loads(self.rfile.read(size), parse_constant=reject)
            compact = self.path == "/compact"
            output = json.dumps(data, ensure_ascii=False, allow_nan=False,
                                indent=None if compact else 2, separators=(",", ":" if compact else ": "))
            self.reply(200, output.encode())
        except json.JSONDecodeError as exc:
            self.reply(400, f"Line {exc.lineno}, column {exc.colno} · {exc.msg}".encode())
        except (ValueError, RecursionError) as exc:
            self.reply(400, str(exc).encode())


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), Tidy).serve_forever()
