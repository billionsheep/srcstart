"""Drive native Studio against real local projects and a changing Git origin."""
import base64
import json
import shutil
import subprocess as sp
import time
import zipfile

from check_sources import git, run, verify
from native_checks import Window, build_observer
from system_checks import (
    apps, assert_gone, cli, fixtures, group_members, home, request, root, state,
    state_path, wait_for,
)


def icon_png(app):
    data = (app / "Contents/Resources/AppIcon.icns").read_bytes()
    offset = 8
    while offset < len(data):
        size = int.from_bytes(data[offset+4:offset+8], "big")
        assert size >= 8
        if data[offset:offset+4] == b"ic07":
            return data[offset+8:offset+size]
        offset += size
    raise AssertionError("no 128 px icon")


def cards(win, label):
    time.sleep(0.35)
    data = win.capture(label)
    assert not data["overflow"]
    return {item["id"][4:]: item for item in data["cards"]}


def archive(win, name):
    win.send("pack-" + name)
    path = win.folder / (name + ".zip")
    wait_for(path.is_file, proc=win.proc)
    output = win.folder / ("unpacked-" + name)
    sp.run(["ditto", "-x", "-k", path, output], check=True)
    verify(output / (name + ".app"))
    print(f"Studio Pack: {path.name} {path.stat().st_size} bytes, codesign strict OK")
    with zipfile.ZipFile(path) as packed:
        return packed.namelist()


def csv_window(win):
    win.send("recipes")
    time.sleep(0.35)
    catalog = win.capture("catalog")
    assert "CSV Lens" in catalog["body"] and "JSON Tidy" in catalog["body"]
    win.send("install-csv-lens")
    bundle = apps / "CSV Lens.app"
    wait_for(bundle.is_dir, proc=win.proc)
    verify(bundle)
    time.sleep(0.65)
    card = cards(win, "csv")["csv-lens"]
    assert "update-csv-lens" not in card["buttons"] and "pack-csv-lens" not in card["buttons"]
    win.send("open-csv-lens")
    guest = win.folder / "guest-csv-lens"
    try:
        rec = wait_for(lambda: state("csv-lens"), proc=win.proc)
        port = rec["port"]
        def loaded():
            for line in (guest / "trace.jsonl").read_text().splitlines():
                event = json.loads(line)
                if event["event"] == "loaded" and event["data"] == f"http://127.0.0.1:{port}/":
                    return True
            return False
        wait_for(loaded, proc=win.proc)
        assert request(port)[0] == 200
        members = group_members(rec["pgid"])
        assert rec["pid"] in members
        def act(cmd):
            path = guest / "action"
            wait_for(lambda: not path.exists(), proc=win.proc)
            tmp = path.with_suffix(".tmp")
            tmp.write_text(cmd)
            tmp.replace(path)
        act("analyze")
        time.sleep(0.3)
        act("capture totals")
        data = wait_for(lambda: json.loads((guest / "totals.json").read_text()), proc=win.proc)
        assert "6 rows · 4 groups" in data["body"] and "42" in data["body"] and not data["errors"]
        image = guest / "totals.png"
        wait_for(image.is_file, proc=win.proc)
        events = [json.loads(line) for line in (guest / "trace.jsonl").read_text().splitlines()]
        number = next(e["data"]["number"] for e in events if e["event"] == "native")
        sp.run([root / "check-window", str(rec["owner_pid"]), str(number), image], check=True)
        act("cmd-w")
        wait_for(lambda: not state_path("csv-lens").exists(), proc=win.proc)
        wait_for(lambda: sp.run(["ps", "-p", str(rec["owner_pid"])], capture_output=True).returncode == 1)
        assert_gone([rec["owner_pid"], *members], port, rec["pgid"])
        print(f'Studio CSV: total 42, PIDs {rec["owner_pid"]} + {members}, port {port} gone')
    finally:
        if state_path("csv-lens").exists():
            run("stop", "csv-lens")


build_observer()
repo = root / "writer"
shutil.copytree(fixtures / "static-hello", repo)
git(repo, "init", "-b", "main")
git(repo, "add", ".")
git(repo, "commit", "-m", "initial")
bare = root / "journal.git"
git(root, "clone", "--bare", str(repo), str(bare))
run("install", bare.as_uri())
(repo / "edition.txt").write_text("second edition")
git(repo, "add", ".")
git(repo, "commit", "-m", "new edition")
git(bare, "fetch", str(repo), "main:main")
folder = root / "local scripts"
folder.mkdir()
script = folder / "solo.py"
shutil.copyfile(fixtures / "py-http-tool/app.py", script)
(folder / "private.txt").write_text("unrelated file")
icon = folder / "icon.svg"
icon.write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">'
                '<circle cx="16" cy="16" r="14" fill="#ef5500"/></svg>')
run("install", script)
run("install", fixtures / "py-http-tool")
expected = icon_png(apps / "solo.app")
icon.write_text(icon.read_text().replace("ef5500", "3366ee"))
with Window("studio-actions", [cli, "studio"]) as win:
    win.event("studio")
    items = cards(win, "library")
    assert set(items) == {"solo", "journal", "py-http-tool"}
    for name, item in items.items():
        assert item["pixels"] == 128 and item["image"].startswith("data:image/png;base64,")
        assert base64.b64decode(item["image"].split(",")[1]) == icon_png(apps / (name + ".app"))
        assert ("update-" + name in item["buttons"]) == (name == "journal")
        assert ("pack-" + name in item["buttons"]) == (name != "journal")
        assert "reveal-" + name in item["buttons"]
    assert base64.b64decode(items["solo"]["image"].split(",")[1]) == expected
    print("Installed ICNS thumbnails matched byte for byte. Reveal targets exist. Finder left closed.")
    win.send("update-journal")
    clone = home / "sources/journal"
    wait_for(lambda: (clone / "edition.txt").is_file(), proc=win.proc)
    time.sleep(0.55)
    assert git(clone, "rev-parse", "HEAD") == git(repo, "rev-parse", "HEAD")
    verify(apps / "journal.app")
    assert "Updated journal" in win.capture("updated")["body"]
    names = archive(win, "solo")
    assert any(n.endswith("/Source/solo.py") for n in names)
    assert not any("private.txt" in n for n in names)
    assert any(n.endswith("/Source/app.py") for n in archive(win, "py-http-tool"))
    csv_window(win)
    win.close()
for name in ("solo", "py-http-tool", "journal", "csv-lens"):
    run("uninstall", name, "--purge-data")
assert not list(apps.iterdir()) and (folder / "private.txt").is_file()
assert not any(p.is_file() for p in home.rglob("*"))
print("Studio Git update, local file and directory Pack, and Python recipe lifecycle passed")
