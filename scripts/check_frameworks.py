"""Optional registry-backed audit of detected frameworks in real signed apps."""
import time
from check_cleanroom import check_empty, executable, purge
from check_sources import run, verify
from native_checks import Window, build_observer
from system_checks import apps, group_members, home, root, state, wait_for

page = """<!doctype html><meta charset="utf-8"><title>Project</title>
<style>body{margin:12%;font:22px system-ui;background:#113434;color:white}
h1{font-size:54px;color:#97f7c0}</style><h1>Project</h1><p>Served on loopback.</p>"""

sources = {
    "fastapi": {
        "app.py": """from fastapi import FastAPI
from fastapi.responses import HTMLResponse

app = FastAPI()

@app.get("/")
def index():
    return HTMLResponse(open("page.html").read())
""",
        "page.html": page.replace("Project", "FastAPI sample"),
        "requirements.txt": "fastapi>=0.115,<1\nuvicorn>=0.32,<1\n",
        "pyproject.toml": "[tool.ruff]\nline-length = 96\n",
    },
    "flask": {
        "app.py": """from flask import Flask

app = Flask(__name__)

@app.get("/")
def index():
    return open("page.html").read()
""",
        "page.html": page.replace("Project", "Flask sample"),
        "pyproject.toml": "[project]\nname='flask-tool'\nversion='0.1'\ndependencies=['Flask>=3,<4']\n",
    },
    "vite": {
        "package.json": '{"private":true,"scripts":{"dev":"vite"},"devDependencies":{"vite":"^7.0.0"}}',
        "index.html": page + '<script type="module" src="/main.js"></script>',
        "main.js": 'document.title = document.querySelector("h1").textContent = "Vite sample"',
    },
}

build_observer()
for kind, files in sources.items():
    name = f"sample-{kind}"
    directory = root / "projects" / name
    directory.mkdir(parents=True)
    for filename, text in files.items():
        (directory / filename).write_text(text)
    assert f'stack = "{kind}"' in run("inspect", directory)
    run("install", directory)
    verify(apps / f"{name}.app")
    title = {"fastapi": "FastAPI", "vite": "Vite", "flask": "Flask"}[kind] + " sample"
    start = time.perf_counter()
    with Window(name, [executable(name)], UV_CACHE_DIR=str(root / "uv-cache"),
                npm_config_cache=str(root / "npm-cache")) as win:
        def ready():
            for event in win.trace():
                if event["event"] == "diagnosis":
                    raise RuntimeError(run("logs", name))
                if event["event"] == "healthy":
                    return True
        wait_for(ready, seconds=70, proc=win.proc)
        page_data = win.rendered(name, title)
        assert title in page_data["body"]
        record = state(name)
        assert record["pid"] in group_members(record["pgid"])
        env = home / "envs" / name
        if kind == "vite":
            assert (env / "node/node_modules/vite/package.json").is_file()
        else:
            assert (env / "venv/pyvenv.cfg").is_file()
        print(f"{kind}: setup to checked page {(time.perf_counter()-start):.2f}s")
        win.close(name)
    if kind != "vite":
        stamp = env / "venv/.srcstart-inputs"
        timestamp = stamp.stat().st_mtime_ns
        empty = root / (kind + "-offline-cache")
        start = time.perf_counter()
        with Window(name + "-offline", [executable(name)], UV_OFFLINE="1", UV_NO_INDEX="1",
                    UV_CACHE_DIR=str(empty)) as win:
            page_data = win.rendered(name, title)
            assert title in page_data["body"] and not empty.exists()
            assert stamp.stat().st_mtime_ns == timestamp
            print(f"{kind}: offline restart to checked page {(time.perf_counter()-start):.2f}s")
            win.close(name)
    assert set(p.name for p in directory.iterdir()) == set(files)
    assert all((directory / path).read_text() == text for path, text in files.items())
    purge(name)
    check_empty()
