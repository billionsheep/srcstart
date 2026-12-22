"""Start a real uv environment, take away its wheel and restart without a resolver."""
import os
import shutil
import subprocess as sp
import time
import zipfile

from check_supervisor import serving, stop
from system_checks import cli, fixtures, home, root, state_path

project = root / "offline-python"
shutil.copytree(fixtures / "py-http-tool", project)
venv = home / "envs" / project.name / "venv"
stamp = venv / ".srcstart-inputs"
wheel = root / "local_units-1.0-py3-none-any.whl"
info = "local_units-1.0.dist-info/"
with zipfile.ZipFile(wheel, "w") as archive:
    archive.writestr("local_units.py", "def to_kg(grams): return grams / 1000\n")
    archive.writestr(info + "METADATA", "Metadata-Version: 2.1\nName: local-units\nVersion: 1.0\n")
    archive.writestr(info + "WHEEL", "Wheel-Version: 1.0\nGenerator: srcstart\n"
                     "Root-Is-Purelib: true\nTag: py3-none-any\n")
    archive.writestr(info + "RECORD", "".join(f"{n},,\n" for n in archive.namelist() + [info + "RECORD"]))

requirements = project / "requirements.txt"
requirements.write_text(wheel.as_uri() + "\n")
config = project / "pyproject.toml"
config.write_text("[tool.ruff]\nline-length = 90\n")
app = project / "app.py"
app.write_text("import local_units\n" + app.read_text().replace(
    "class Counter(", 'PAGE += str(local_units.to_kg(3525)).encode()\nclass Counter('))


def launch(index, install, create=False):
    cache = root / f"uv-cache-{index}"
    start = time.perf_counter()
    with serving(project, b"3.525", UV_OFFLINE="1", UV_CACHE_DIR=str(cache),
                 UV_NO_INDEX="1") as (proc, rec):
        elapsed = (time.perf_counter() - start) * 1000
        stages = (root / (project.name + ".txt")).read_text()
        assert ("Resolving Python dependencies" in stages) == install, stages
        assert ("Creating an isolated Python environment" in stages) == create, stages
        if not install:
            assert not cache.exists(), "unexpected uv invocation"
        assert stamp.stat().st_size == 32
        print(f"{index}: install={install}, create={create}, HTTP with imported wheel in {elapsed:.1f} ms")
        stop(project.name, proc, rec)
        return stamp.read_bytes(), stamp.stat().st_mtime_ns


first = launch("initial", True, True)
unavailable = wheel.rename(wheel.with_suffix(".away"))
assert launch("offline", False) == first
# A failed install must not leave an old stamp usable after the inputs are reverted.
requirements.write_text(wheel.as_uri() + "\n# changed\n")
failed = sp.run([cli, "serve", project], timeout=10, capture_output=True,
                env=dict(os.environ, UV_OFFLINE="1", UV_NO_INDEX="1", UV_CACHE_DIR=str(root / "cold")))
assert failed.returncode and b"Resolving Python dependencies" in failed.stderr, failed
assert not stamp.exists() and not state_path(project.name).exists()
unavailable.rename(wheel)
requirements.write_text(wheel.as_uri() + "\n")
assert launch("retry", True)[0] == first[0]
requirements.write_text(wheel.as_uri() + "\n# updated\n")
updated = launch("requirements", True)
assert updated[0] != first[0]
config.write_text("[project]\nname = 'offline'\nversion = '0.1'\ndependencies = ['local-units==1.0']\n")
declared = launch("pyproject", True)
assert declared[0] != updated[0]
(project / "uv.lock").write_text("version = 1\n")
locked = launch("lock", True)
assert locked[0] != declared[0]
venv.rename(venv.with_name("old-venv"))
assert launch("rebuild", True, True)[0] == locked[0]
print("Python cache: missing wheel, empty cache, offline restart, invalidation and retries passed")
