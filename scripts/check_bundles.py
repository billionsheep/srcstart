"""Verify native packaging with no Rust or project runtimes on the install PATH."""
import hashlib
import os
import plistlib
import shutil
import subprocess as sp
import sys
import time
from pathlib import Path

root = Path(os.environ["TEST_ROOT"])
apps = Path(os.environ["SRCSTART_APPS_DIR"])
home = Path(os.environ["SRCSTART_HOME"])
binary = Path(os.environ["CARGO_TARGET_DIR"]) / "release/srcstart"
runner = binary.with_name("srcstart-runner")
original = hashlib.sha256(runner.read_bytes()).digest()
empty = root / "empty-path"
empty.mkdir()
fixtures = ["static-hello", "py-http-tool", "py-uv-pep723", "node-web-tool"]


def cli(*args, success=True):
    result = sp.run([binary, *args], env=dict(os.environ, PATH=str(empty)),
                    capture_output=True, text=True, timeout=10)
    assert (result.returncode == 0) == success, (args, result.stdout, result.stderr)
    return result.stdout


def verify_macos(bundle, app_id):
    sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    contents = bundle / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    assert info["CFBundleIdentifier"] == "dev.srcstart.app." + app_id
    assert info["NSHighResolutionCapable"] and not info["LSUIElement"]
    exe = contents / "MacOS" / info["CFBundleExecutable"]
    assert os.access(exe, os.X_OK) and not os.path.samefile(exe, runner)
    resources = contents / "Resources"
    assert (resources / "app.toml").read_bytes() == (home / "apps" / f"{app_id}.toml").read_bytes()
    icon = resources / info["CFBundleIconFile"]
    assert icon.read_bytes()[:4] == b"icns"
    iconset = root / (app_id + ".iconset")
    sp.run(["iconutil", "-c", "iconset", icon, "-o", iconset], check=True)
    for size in (16, 32, 128, 256, 512):
        for scale in ("", "@2x"):
            file = iconset / f"icon_{size}x{size}{scale}.png"
            data = file.read_bytes()
            assert data[:8] == b"\x89PNG\r\n\x1a\n"
            assert int.from_bytes(data[16:20], "big") == size * (2 if scale else 1)
    return icon.stat().st_size


assert sys.platform == "darwin", "M1 requires macOS codesign and iconutil"
assert shutil.which("cargo", path=str(empty)) is None
for name in fixtures:
    src = Path("fixtures") / name
    assert f'id = "{name}"' in cli("inspect", src)
    start = time.perf_counter()
    output = cli("install", src)
    elapsed = (time.perf_counter() - start) * 1000
    assert elapsed < 2000, (name, elapsed)
    assert f"Installed {name} at " in output
    icon_size = verify_macos(apps / (name + ".app"), name)
    print(f"{name}: {elapsed:.1f} ms, codesign OK, 10 ICNS layers ({icon_size} bytes)")
    cli("install", src, success=False)
    assert original == hashlib.sha256(runner.read_bytes()).digest()
assert sorted(line.split("\t")[0] for line in cli("list").splitlines()) == sorted(fixtures)
cli("uninstall", "../apps", success=False)
for name in fixtures:
    cli("uninstall", name)
assert cli("list") == ""
assert not list(apps.iterdir())
assert not any(p.is_file() or p.is_symlink() for p in home.rglob("*"))
print("0 bundles, 0 registration files after uninstall")
