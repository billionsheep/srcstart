"""An offline two-column CSV chart. Only the local Python process reads the rows."""
import csv
import io
import json
import math
import os
from collections import defaultdict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PAGE = """<!doctype html>
<html lang="en"><meta charset="utf-8"><title>CSV Lens</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
*{box-sizing:border-box}
body{margin:0;background:#f6f7f4;color:#162e33;font:15px/1.4 -apple-system,system-ui,sans-serif}
main{max-width:1080px;margin:auto;padding:30px 4%}
header,.row,.tag{display:flex;align-items:center;gap:12px}
header{margin-bottom:26px}
header svg{background:#135957;border-radius:13px;padding:9px}
h1,h2,p{margin:0}
h1{font-size:27px;letter-spacing:-1px}
h2{font-size:17px;letter-spacing:-.3px}
p,#status{color:#5b7070;font-size:13px;margin-top:4px}
.tag{font:13px ui-monospace,monospace;color:#176550;background:#ddede6;border-radius:30px;padding:7px 13px;margin-left:auto;gap:7px}
.tag:before{content:"";width:7px;height:7px;border-radius:50%;background:#298665}
section{display:grid;grid-template-columns:1fr 1.1fr;gap:22px}
article{min-width:0;display:flex;flex-direction:column}
#plot{padding:22px 24px;background:white;border:1px solid #dce4df;border-radius:18px}
textarea{resize:vertical;font:15px/1.65 ui-monospace,monospace;min-height:270px;margin:15px 0;
background:white;color:inherit;border:1px solid #ccd9d4;border-radius:13px;padding:16px;width:100%;flex:1}
button{cursor:pointer;font:600 14px system-ui;border:0;border-radius:10px;padding:12px 16px;color:#1d5959;background:#e3ebe6}
button:hover{filter:brightness(.94)}
#analyze{background:#125e5a;color:white;flex:1}
#total{font-size:42px;letter-spacing:-1.4px;margin-top:3px;font-variant-numeric:tabular-nums}
.row{justify-content:space-between}
#bars{max-height:250px;overflow-y:auto}
#bars .row{margin-top:14px;font-weight:550}
#bars div span{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.track{height:11px;border-radius:4px;background:#edf1ef;margin-top:6px}
.fill{height:100%;background:#228579;border-radius:inherit}
#bars .track:nth-child(4n) .fill{background:#6bb5a0}
#status{margin-top:auto;padding-top:14px}
#status.error{color:#a7391a}
@media(max-width:640px){section{grid-template-columns:1fr}textarea{min-height:185px}}
</style>
<main>
<header><svg width="44" height="44" viewBox="0 0 24 24" fill="none" stroke="#a0ecce" stroke-width="3" stroke-linecap="round"><path d="M4 19v-5m8 5V4m8 15V9"/></svg>
<h1>CSV Lens</h1><span class="tag">Local Python</span></header>
<section><article>
<label for="rows"><h2>Source data</h2></label>
<p>Paste a category and a number per row.</p>
<textarea spellcheck="false" id="rows">Project,Hours
Design,8
Research,6
Development,18
Design,4
Writing,4
Development,2</textarea>
<div class="row"><button id="sample">Next sample</button><button id="analyze">Analyze CSV →</button></div>
</article>
<article id="plot" aria-live="polite"><h2 id="label">Totals by category</h2>
<strong id="total"></strong><div id="bars"></div>
<p id="status">Choose Analyze CSV to group the rows and calculate totals.</p>
</article></section></main>
<script>
const el=id=>document.getElementById(id);
const samples=[el('rows').value,'Channel,Orders\\nShop,42\\nWebsite,75\\nMarket,28\\nWebsite,15\\nShop,8'];
let sample=0;
function reset(){
  el('bars').replaceChildren();el('total').textContent='';
  el('label').textContent='Totals by category';
  el('status').className='';el('status').textContent='Choose Analyze CSV to calculate totals.';
}
el('rows').oninput=reset;
el('sample').onclick=()=>{el('rows').value=samples[++sample%samples.length];reset()};
el('analyze').onclick=async()=>{
  reset();
  const data=el('rows').value;
  try{
    const response=await fetch('/analyze',{method:'POST',headers:{'Content-Type':'text/csv'},body:data});
    const result=await response.json();
    if(el('rows').value!==data)return;
    if(!response.ok)throw new Error(result.error);
    el('label').textContent=result.value+' by '+result.key;
    el('total').textContent=result.total.toLocaleString();
    for(const [name,n] of result.groups){
      const line=document.createElement('div');line.className='row';
      for(const text of [name,n.toLocaleString()]){
        const span=document.createElement('span');span.textContent=text;line.append(span);
      }
      const bar=document.createElement('div'),fill=document.createElement('div');
      bar.className='track';fill.className='fill';
      fill.style.width=(n/(result.groups[0][1]||1)*100)+'%';
      bar.append(fill);el('bars').append(line,bar);
    }
    el('status').textContent=result.rows+' rows · '+result.groups.length+' groups · Calculated locally';
  }catch(error){el('status').textContent=error.message;el('status').className='error'}
};
</script></html>""".encode()


def analyze(text):
    reader = csv.reader(io.StringIO(text), strict=True)
    header = next(reader, [])
    if len(header) != 2 or not all(name.strip() for name in header):
        raise ValueError("Start with two column names, such as Project,Hours.")
    totals = defaultdict(float)
    count = 0
    for number, row in enumerate(reader, 2):
        if not row:
            continue
        try:
            key, raw = row
            value = float(raw)
            if not key.strip() or not math.isfinite(value) or value < 0:
                raise ValueError
        except ValueError:
            raise ValueError(f"Row {number} needs a category and a nonnegative number.") from None
        totals[key.strip()] += value
        count += 1
    if not count or len(totals) > 500 or not math.isfinite(sum(totals.values())):
        raise ValueError("Use 1–500 categories with finite totals.")
    return dict(key=header[0], value=header[1], total=sum(totals.values()), rows=count,
                groups=sorted(totals.items(), key=lambda pair: -pair[1]))


class CSVHandler(BaseHTTPRequestHandler):
    def reply(self, code, content, kind):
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
        if self.path != "/analyze" or self.headers.get_content_type() != "text/csv":
            return self.send_error(400)
        try:
            size = int(self.headers.get("Content-Length", "-1"))
            if not 0 <= size <= 1_000_000:
                raise ValueError("Paste up to 1 MB of CSV.")
            result = analyze(self.rfile.read(size).decode("utf-8-sig"))
            self.reply(200, json.dumps(result).encode(), "application/json")
        except (csv.Error, ValueError) as exc:
            self.reply(400, json.dumps({"error": str(exc)}).encode(), "application/json")


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", int(os.environ["PORT"])), CSVHandler).serve_forever()
