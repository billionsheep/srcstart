import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';

createServer((req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
  res.end(`<!doctype html><title>Node UUID</title>
<style>body{margin:12%;font:22px system-ui;color:#283b22;background:#edf5d8}
code{display:block;background:#fff;padding:1em;border-radius:12px;overflow-wrap:anywhere}
a{display:inline-block;margin-top:2em;color:inherit}</style>
<h1>Random UUID</h1><code>${randomUUID()}</code><a href="/">Generate another ↗</a>`);
}).listen(Number(process.env.PORT), '127.0.0.1');
