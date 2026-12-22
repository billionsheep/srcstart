"""Audit the complete Git index, document links and the saved macOS recording."""
import json
import os
import re
import subprocess as sp
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

from markdown_it import MarkdownIt
from PIL import Image, ImageChops, ImageStat
from record_demo import chart_totals, digest, encode_gif
from system_checks import preferred, root

media = Path("docs/media")
images = {".png", ".gif", ".jpg", ".jpeg", ".webp", ".ico", ".svg"}


def tracked_files():
    listing = sp.check_output(["git", "ls-files", "--stage", "-z"])
    blobs = {}
    for row in listing.split(b"\0")[:-1]:
        fields, name = row.split(b"\t", 1)
        mode, oid, stage = fields.split()
        path = Path(name.decode())
        assert stage == b"0" and mode in (b"100644", b"100755"), path
        assert not set(path.parts) & {"target", "dist", ".DS_Store", ".srcstart-test-home"}, path
        assert not any(part.lower().endswith((".app", ".dmg", ".zip", ".mp4", ".mov", ".gz",
                                              ".exe", ".msi", ".appimage", ".dylib", ".dll"))
                       for part in path.parts), path
        assert path.is_file() and not path.is_symlink(), path
        blobs[path] = oid
    # Count every path, including files that happen to share the same Git object.
    sizes = sp.check_output(["git", "cat-file", "--batch-check=%(objectsize)"],
                            input=b"\n".join(blobs.values()) + b"\n").splitlines()
    assert len(sizes) == len(blobs) > 0
    total = sum(map(int, sizes))
    assert total < 5_000_000, f"{total} tracked bytes must be below 5 MB"
    print(f"Git index: {len(blobs)} tracked files, {total:,} bytes before compression")
    return set(blobs)


class Document(HTMLParser):
    """Parse rendered Markdown so references, tables and inline HTML count too."""
    def __init__(self, text):
        super().__init__()
        self.links = []
        self.anchors = set()
        self.heading = None
        self.feed(text)
        self.close()

    def handle_starttag(self, tag, attrs):
        if re.fullmatch("h[1-6]", tag):
            self.heading = []
        for key, value in attrs:
            if key == "id" or (tag == "a" and key == "name"):
                self.anchors.add(value)
            if key in ("href", "src"):
                self.links.append((value, tag == "img"))

    def handle_data(self, data):
        if self.heading is not None:
            self.heading.append(data)

    def handle_endtag(self, tag):
        if self.heading is not None and re.fullmatch("h[1-6]", tag):
            title = "".join(self.heading).strip().lower()
            slug = re.sub(r"[^\w -]", "", title).replace(" ", "-")
            candidate = slug
            index = 0
            while candidate in self.anchors:
                index += 1
                candidate = f"{slug}-{index}"
            self.anchors.add(candidate)
            self.heading = None


def check_links(files):
    md = MarkdownIt("commonmark", {"html": True}).enable("table")
    docs = {}
    for path in sorted(files):
        if path.suffix.lower() in (".md", ".html", ".htm"):
            text = path.read_text()
            docs[path] = Document(md.render(text) if path.suffix.lower() == ".md" else text)
    dirs = {parent for path in files for parent in path.parents}
    count = 0
    for path, doc in docs.items():
        for url, image in doc.links:
            assert url, f"Empty URL in {path}"
            ref = urlsplit(url)
            if ref.scheme or ref.netloc:
                continue
            raw = unquote(ref.path)
            target = path.parent / raw if raw else path
            target = target.resolve().relative_to(Path.cwd())
            assert target in files or target in dirs, f"{path} → untracked or missing {url}"
            if image:
                assert target in files and target.suffix.lower() in images, f"{path} → {url}"
            if ref.fragment:
                anchor = unquote(ref.fragment)
                assert target in docs and anchor in docs[target].anchors, f"{path} → missing anchor {url}"
            count += 1
    print(f"Checked {count} relative links, images and anchors in {len(docs)} documents")


def check_images(files):
    for path in sorted(files):
        ext = path.suffix.lower()
        if ext == ".svg":
            svg = ET.parse(path).getroot()
            assert svg.tag.split("}")[-1] == "svg" and len(svg), path
        elif ext in images:
            with Image.open(path) as picture:
                assert picture.format == Image.registered_extensions()[ext], path
                picture.verify()
            with Image.open(path) as picture:
                picture.load()
                if path == media / "auto-doctor.png":
                    assert picture.width >= 800 and picture.height >= 500
                    assert ImageStat.Stat(picture.convert("L")).stddev[0] > 5
        else:
            continue
        print(f"Image decoded: {path}")


def check_timeline(proof):
    rows = proof["observations"]
    assert proof["port"] == preferred("csv-lens")
    assert proof["chart_totals"] == {"hours": 42, "orders": 168}
    assert proof["studio_window"] != proof["runner_window"]
    assert min(proof[k] for k in ("studio_pid", "studio_window", "runner_window")) > 0
    tree = set(proof["pids"])
    assert len(tree) == len(proof["pids"]) >= 3 and min(tree) > 0
    assert proof["studio_pid"] not in tree
    assert {proof["runner_pid"], proof["python_pid"]} < tree
    assert proof["runner_pid"] != proof["python_pid"]
    assert 0 < proof["close_and_check_ms"] < 2000
    assert rows[0]["seconds"] == 0 and rows[-1]["seconds"] < 15
    assert all(a["seconds"] < b["seconds"] for a, b in zip(rows, rows[1:]))
    assert rows[0]["pids"] == rows[0]["listeners"] == []
    assert rows[-1]["pids"] == rows[-1]["listeners"] == []
    phases = []
    for row in rows:
        if not phases or phases[-1]["action"] != row["action"]:
            phases.append(row)
        assert set(row["pids"]) <= tree
        assert row["listeners"] in ([], [proof["python_pid"]])
        if row["action"] in ("Analyze CSV", "Next sample"):
            assert set(row["pids"]) == tree and row["listeners"] == [proof["python_pid"]]
    assert [row["action"] for row in phases] == [
        "Recipes  /  CSV Lens", "Install CSV Lens", "Open CSV Lens", "Analyze CSV",
        "Next sample", "Analyze CSV", "⌘W   Close window", "Window closed"]
    assert phases[-2]["pids"] and phases[-2]["listeners"]
    assert not phases[-1]["pids"] and not phases[-1]["listeners"]
    print(f"CSV Lens: {sorted(tree)} and listener on {proof['port']} cleared, "
          f"close and checks {proof['close_and_check_ms']} ms")
    return phases


def check_recording():
    gif = media / "demo.gif"
    proof = json.loads((media / "demo.json").read_text())
    assert gif.stat().st_size == proof["gif_bytes"] < 2_500_000
    assert digest(gif) == proof["gif_sha256"]
    assert digest(media / "auto-doctor.png") == proof["doctor_sha256"]
    assert digest(Path("recipes/csv-lens/app.py")) == proof["recipe_sha256"]
    assert proof["capture"] == "ScreenCaptureKit SCStream + SCRecordingOutput"
    assert 15 <= proof["source_seconds"] < 17 and re.fullmatch("[0-9a-f]{64}", proof["source_sha256"])
    phases = check_timeline(proof)
    # Sample halfway through each stable action at 20 fps. Skip the Cmd+W transition.
    # Compare the app area only, excluding the recorder's bottom strip.
    times = [row["seconds"] for row in phases]
    moments = [round((start + end) / 2 * 20) for start, end in zip(times[:-2], times[1:])]
    moments.append(round((times[-1] + 15) / 2 * 20))
    with Image.open(gif) as movie:
        assert movie.n_frames == 300 and movie.info["loop"] == 0
        assert movie.width >= 1000 and movie.height >= 800
        elapsed = 0
        previous = None
        for i in range(movie.n_frames):
            movie.seek(i)
            movie.load()
            assert movie.info["duration"] == 50, i
            elapsed += movie.info["duration"]
            if i in moments:
                region = movie.crop((100, 100, movie.width - 100, movie.height - 200)).convert("L")
                assert ImageStat.Stat(region).stddev[0] > 5, f"Blank demo frame {i}"
                if previous is not None:
                    delta = ImageStat.Stat(ImageChops.difference(previous, region)).mean[0]
                    assert delta > 1, f"Missing visible app change at frame {i}"
                previous = region
        assert elapsed == 15_000
        assert proof["gif"] == dict(width=movie.width, height=movie.height,
                                    frames=movie.n_frames, duration_ms=elapsed)
        print(f"Uncut take metadata: {movie.width}×{movie.height}, {movie.n_frames} frames, "
              f"{elapsed} ms, {gif.stat().st_size:,} bytes")
    if os.environ.get("SRCSTART_CAPTURE_SOURCE"):
        source = Path(os.environ["SRCSTART_CAPTURE_SOURCE"])
        assert digest(source) == proof["source_sha256"]
        captures = source.parent / "studio/guest-csv-lens"
        if captures.is_dir():
            assert chart_totals(captures) == proof["chart_totals"]
        output = root / "reproduced.gif"
        encode_gif(source, output)
        assert output.read_bytes() == gif.read_bytes(), "Capture did not reproduce the tracked GIF"
        print("Original recording matched SHA-256 and reproduced the GIF byte for byte")


if __name__ == "__main__":
    files = tracked_files()
    assert {media / f for f in ("demo.gif", "auto-doctor.png", "demo.json")} <= files
    check_links(files)
    check_images(files)
    check_recording()
