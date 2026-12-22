"""Managed repo update, recipe installation, isolated portable launch."""
import http.client
import json
import os
import shutil
import subprocess as sp
import time
import zipfile
from native_checks import Window, build_observer
from system_checks import apps, cli, fixtures, home, root, state


def git(cwd, *args):
    return sp.check_output(["git", "-c", "user.name=SrcStart tests", "-c",
                            "user.email=tests@example.invalid", "-c","commit.gpgsign=false",
                            "-c","core.hooksPath=/dev/null", *args], cwd=cwd, text=True).strip()


def run(*args, ok=True):
    result = sp.run([cli, *args], capture_output=True, text=True, timeout=20)
    assert (result.returncode == 0) == ok, (args, result.stderr)
    return result.stdout if ok else result.stderr


def verify(bundle):
    sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)


def source():
    repo = root / "working copy"
    shutil.copytree(fixtures / "static-hello", repo)
    git(repo, "init", "-b", "main")
    git(repo, "add", "index.html")
    git(repo, "commit", "-m", "initial")
    (repo / "info.txt").write_text("First version")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "initial info")
    bare = root / "upstream path" / "journal.git"
    bare.parent.mkdir()
    git(root, "clone", "--bare", str(repo), str(bare))
    start = time.perf_counter()
    run("install", bare.as_uri())
    elapsed = (time.perf_counter()-start)*1000
    clone = home / "sources/journal"
    bundle = apps / "journal.app"
    assert git(clone, "rev-parse", "--is-shallow-repository") == "true"
    assert git(clone, "rev-list", "--count", "HEAD") == "1"
    assert git(clone, "rev-parse", "HEAD") == git(repo, "rev-parse", "HEAD")
    verify(bundle)
    print(f"file URL bare clone + signed install {elapsed:.1f} ms, depth 1")
    original = (repo / "index.html").read_text()
    (repo / "index.html").write_text(original.replace("Static Hello", "Journal"))
    git(repo, "commit", "-am", "new version")
    git(bare, "fetch", str(repo), "main:main")
    changed = clone / "info.txt"
    changed.write_text("Local notes")
    assert "local changes" in run("update", "journal", ok=False)
    assert changed.read_text() == "Local notes"
    changed.write_text("First version")
    run("update", "journal")
    assert "Journal" in (clone / "index.html").read_text()
    verify(bundle)
    before = git(clone, "rev-parse", "HEAD")
    (repo / "srcstart.toml").write_text("name = 'Renamed'\nstack = 'static-dir'\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "incompatible rename")
    git(bare, "fetch", str(repo), "main:main")
    assert "name change" in run("update", "journal", ok=False)
    assert git(clone, "rev-parse", "HEAD") == before
    verify(bundle)
    with Window("updated", [bundle / "Contents/MacOS/srcstart-runner"]) as win:
        win.rendered("journal", "Paper · Journal")
        assert "close journal" in run("uninstall", "journal", ok=False)
        win.close("journal")
    run("uninstall", "journal", "--purge-data")
    assert not clone.exists() and not bundle.exists()
    assert (repo / "index.html").is_file()
    print("updated source rendered, rejected dirty update and rolled back incompatible rename")


def post(app_id, path, content, body, expected=200):
    connection = http.client.HTTPConnection("127.0.0.1", state(app_id)["port"], timeout=3)
    try:
        connection.request("POST", path, body.encode(), {"Content-Type": content})
        response = connection.getresponse()
        data = response.read().decode()
        assert response.status == expected, (response.status, data)
        return data
    finally:
        connection.close()


def recipes():
    catalog = run("recipes").splitlines()
    assert len(catalog) >= 6 and any(row.startswith("it-tools\t") for row in catalog)
    assert "unknown recipe" in run("install", "recipe:undefined", ok=False)
    embedded = [("paper", "Paper", "Paper · Static Hello"), ("uuid", "UUID Desk", "Node UUID"),
                ("csv-lens", "CSV Lens", "CSV Lens"), ("json-tidy", "JSON Tidy", "JSON Tidy")]
    assert {slug for slug, _, _ in embedded} == {row.split("\t")[0] for row in catalog if "builtin:" in row}
    for slug, name, title in embedded:
        run("install", f"recipe:{slug}")
        app = apps / f"{name}.app"
        verify(app)
        with Window(slug,[app / "Contents/MacOS/srcstart-runner"]) as win:
            win.rendered(slug, title)
            if slug == "csv-lens":
                rows = 'Category,Sales\n"Tea, black",3\nCoffee,6\n"Tea, black",4'
                result = json.loads(post(slug, "/analyze", "text/csv", rows))
                assert result["total"] == 13 and result["groups"] == [["Tea, black", 7], ["Coffee", 6]]
                assert "Row 2" in post(slug, "/analyze", "text/csv", "A,B\na,NaN", 400)
                win.send("analyze")
                time.sleep(0.3)
                data = win.capture("chart")
                assert "6 rows · 4 groups" in data["body"] and "42" in data["body"], data
            if slug == "json-tidy":
                assert "Line 2" in post(slug, "/format", "application/json", '{\ninvalid}', 400)
                assert post(slug, "/compact", "application/json", '{ "a": [1, 2] }') == '{"a":[1,2]}'
                win.send("format")
                time.sleep(0.3)
                data = win.capture("formatted")
                assert "Valid JSON" in data["body"] and '\n  "project"' in data["note"], data
            win.close(slug)
        run("uninstall",slug,"--purge-data")
    print(f"{len(catalog)} recipes, all {len(embedded)} built-in recipes rendered, no checkout required")


def portable(install_first=False):
    project = root / "portable-counter"
    shutil.copytree(fixtures / "py-http-tool", project)
    (project / ".env").write_text("not for export")
    (project / "private.key").write_text("not for export")
    (project / "ignored.txt").write_text("not for export")
    (project / ".gitignore").write_text("ignored.txt\n")
    (project / "reference").symlink_to(root / "private-document")
    if install_first:
        run("install", project)
        verify(apps / "portable-counter.app")
    archive = root / "demo app.zip"
    run("pack", project, "-o", archive)
    with zipfile.ZipFile(archive) as package:
        entries = package.namelist()
        assert any(path.endswith("/Source/app.py") for path in entries)
        assert not any(path.endswith((".env", ".key", "ignored.txt", "reference")) for path in entries)
        manifest = next(path for path in entries if path.endswith("/app.toml"))
        assert b'root = "Source"' in package.read(manifest) and bytes(root) not in package.read(manifest)
    run("pack", project, "-o", archive, ok=False)
    project.rename(root / "original moved")
    clean = root / "clean launch"
    clean.mkdir()
    sp.run(["ditto", "-x", "-k", archive, clean], check=True)
    bundle = clean / "portable-counter.app"
    verify(bundle)
    opts = {"SRCSTART_TEST_PERSIST": "1"} if install_first else {}
    with Window("exported", [bundle / "Contents/MacOS/srcstart-runner"], cwd=clean,
                WORKER_PID_FILE=str(root / "pack-worker.pid"), **opts) as win:
        win.rendered("portable-counter", "Python Counter")
        assert (root / "pack-worker.pid").is_file()
        win.close("portable-counter")
    verify(bundle)
    print(f"relocated archive {archive.stat().st_size} bytes, signature intact after launch")


if __name__ == "__main__":
    build_observer()
    source()
    recipes()
    portable()
    assert not list((home / "run").iterdir())

# Optional live upstream pass. The deterministic gate uses the bare local origin.
if __name__ == "__main__" and os.environ.get("SRCSTART_VERIFY_NETWORK") == "1":
    for line in run("recipes").splitlines():
        slug, name, url = line.split("\t")
        if url.startswith("https://github.com/"):
            sp.run([cli, "install", f"recipe:{slug}"], check=True, timeout=180)
            verify(apps / f"{name}.app")
            checkout = home / "sources" / slug
            assert git(checkout, "rev-parse", "--is-shallow-repository") == "true"
            print(slug, git(checkout, "rev-parse", "--short", "HEAD"), "codesign OK")
            run("uninstall", slug, "--purge-data")
