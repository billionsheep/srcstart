"""Run the Studio recipe controls during one live ScreenCaptureKit recording."""
import csv
import hashlib
import json
import platform
import shutil
import subprocess as sp
import time
from datetime import date
from pathlib import Path

from native_checks import Window, build_observer
from system_checks import (
    apps, assert_gone, cli, home, preferred, request, root, state,
    state_path, wait_for,
)

app_id = "csv-lens"
port = preferred(app_id)
bundle = apps / "CSV Lens.app"
guest = root / "studio/guest-csv-lens"
recorder = None
origin = None
known = set()
events = []
active = None
action = "Recipes  /  CSV Lens"
verified = False
window = None


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def elapsed():
    return time.perf_counter() - origin if origin else 0


def trace():
    return [json.loads(line) for line in (guest / "trace.jsonl").read_text().splitlines()
            if line.endswith("}")]


def send_guest(cmd):
    file = guest / "action"
    wait_for(lambda: not file.exists(), seconds=1, proc=recorder)
    tmp = file.with_suffix(".tmp")
    tmp.write_text(cmd)
    tmp.replace(file)


def sample(finish=False):
    # Count OS processes from the runner's ancestry and process group. Continue
    # checking all observed PIDs even after the supervisor removes its state file.
    global active, window
    if recorder and recorder.poll() is not None:
        raise RuntimeError("screen stream stopped")
    if (guest / "trace.jsonl").exists() and not window:
        for event in trace():
            if event["event"] == "native":
                window = event["data"]["number"]
    if state_path(app_id).exists() and not active:
        record = state(app_id)
        assert record["port"] == port
        active = record
        known.update((active["pid"], active["owner_pid"]))
    rows = sp.check_output(["ps", "-axo", "pid=,ppid=,pgid="], text=True).splitlines()
    table = [tuple(map(int, row.split())) for row in rows]
    if active:
        while True:
            count = len(known)
            known.update(pid for pid, parent, group in table if parent in known or group == active["pgid"])
            if len(known) == count:
                break
    live = sorted(pid for pid, _, _ in table if pid in known)
    tcp = sp.run(["lsof", "-nP", "-a", f"-iTCP:{port}", "-sTCP:LISTEN", "-Fp"],
                 text=True, capture_output=True, timeout=2)
    assert tcp.returncode in (0, 1) and not tcp.stderr, tcp
    listeners = sorted(int(line[1:]) for line in tcp.stdout.splitlines() if line.startswith("p"))
    if verified:
        assert not live and not listeners
    process_text = f"{len(live)} alive"
    if active and active["pid"] in live:
        process_text += f'  ·  Python {active["pid"]}'
    elif known:
        process_text += f"  ·  {len(known)-len(live)} exited"
    status = dict(action=action, processes=process_text, verified=verified, finish=finish,
                  listener=f"{len(listeners)} listening  ·  :{port}")
    if active and window:
        status["guest"] = [active["owner_pid"], window]
    tmp = root / "meter.tmp"
    tmp.write_text(json.dumps(status))
    tmp.replace(root / "monitor.json")
    event = dict(seconds=round(elapsed(), 3), action=action, pids=live, listeners=listeners)
    if not events or any(event[k] != events[-1][k] for k in ("action", "pids", "listeners")):
        events.append(event)
        print(event)
    return live, listeners


def until(second):
    while elapsed() < second:
        sample()
        time.sleep(max(0, min(0.12, second - elapsed())))


def capture_guest(label, expected):
    send_guest("capture " + label)
    data = wait_for(lambda: json.loads((guest / (label + ".json")).read_text()), proc=recorder)
    assert data["title"] == "CSV Lens" and not data["errors"] and expected in data["body"], data
    image = guest / (label + ".png")
    wait_for(image.is_file, proc=recorder)
    sp.run([root / "check-window", str(active["owner_pid"]), str(window), image], check=True)


def chart_totals(folder):
    totals = {}
    for label in ("hours", "orders"):
        page = json.loads((folder / f"{label}.json").read_text())
        header, *rows = csv.reader(page["note"].splitlines())
        lines = page["body"].splitlines()
        heading = f"{header[1]} by {header[0]}"
        value = int(lines[lines.index(heading) + 1])
        assert value == sum(int(row[1]) for row in rows)
        totals[label] = value
    return totals


def record(win):
    global recorder, origin, action, verified
    win.event("studio")
    win.send("recipes")
    time.sleep(0.5)
    assert "CSV Lens" in win.capture("recipes")["body"]
    assert sample() == ([], [])
    recorder = sp.Popen([root / "record-windows", root, str(win.proc.pid),
                         str(win.native["data"]["number"])])
    wait_for(lambda: (root / "recording").exists(), seconds=6, proc=recorder)
    origin = time.perf_counter()
    until(1.9)
    action = "Install CSV Lens"
    win.send("install-csv-lens")
    wait_for(bundle.is_dir, seconds=2, proc=win.proc)
    sp.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    assert (home / "sources/csv-lens/app.py").read_bytes() == Path("recipes/csv-lens/app.py").read_bytes()
    until(3.3)
    assert "Open" in win.capture("installed")["body"]
    until(4.2)
    action = "Open CSV Lens"
    win.send("open-csv-lens")
    until(6.4)
    assert active and window and (root / "guest-added").is_file()
    live, listeners = sample()
    assert active["pid"] in live and active["owner_pid"] in live and len(live) >= 3
    assert listeners == [active["pid"]] and request(port)[0] == 200
    assert any(e["event"] == "loaded" and e["data"] == f"http://127.0.0.1:{port}/" for e in trace())
    capture_guest("ready", "Source data")
    until(6.9)
    action = "Analyze CSV"
    send_guest("analyze")
    until(7.7)
    capture_guest("hours", "6 rows · 4 groups")
    until(8.9)
    action = "Next sample"
    send_guest("sample")
    until(9.9)
    action = "Analyze CSV"
    send_guest("analyze")
    until(10.6)
    capture_guest("orders", "5 rows · 3 groups")
    until(11.8)
    action = "⌘W   Close window"
    closing = elapsed()
    send_guest("cmd-w")
    while elapsed() < 13.8:
        if sample() == ([], []) and not state_path(app_id).exists():
            break
    assert_gone(known, port, active["pgid"])
    assert not state_path(app_id).exists()
    assert any(e["event"] == "cmd-w" and e["data"] for e in trace())
    assert [e["event"] for e in trace()][-2:] == ["closing", "reaped"]
    close_ms = round((elapsed() - closing) * 1000, 1)
    assert close_ms < 2000
    verified = True
    action = "Window closed"
    until(14)
    assert "0 running" in win.capture("stopped")["body"]
    until(15.35)
    sample(finish=True)
    assert recorder.wait(timeout=8) == 0 and (root / "finished").exists()
    return dict(studio_pid=win.proc.pid, studio_window=win.native["data"]["number"],
                runner_pid=active["owner_pid"], runner_window=window, pids=sorted(known),
                python_pid=active["pid"], port=port, close_and_check_ms=close_ms, observations=events,
                chart_totals=chart_totals(guest))


def media_info(path):
    fields = "stream=width,height,nb_frames,duration"
    stream, = json.loads(sp.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0",
                                          "-show_entries", fields, "-of", "json", path]))["streams"]
    return dict(width=stream["width"], height=stream["height"], frames=int(stream["nb_frames"]),
                duration_ms=round(float(stream["duration"]) * 1000))


def encode_gif(movie, gif):
    # Only trim the settling tail. Keep a single timeline, with no cuts or speed change.
    filters = ("fps=20,trim=duration=15,split[scene][copy];"
               "[copy]palettegen=stats_mode=full[palette];"
               "[scene][palette]paletteuse=dither=none:diff_mode=rectangle")
    sp.run(["ffmpeg", "-v", "error", "-i", movie, "-filter_complex", filters, "-loop", "0", gif], check=True)


def encode(proof):
    movie = root / "take.mp4"
    gif = root / "demo.gif"
    duration = float(sp.check_output(["ffprobe", "-v", "error", "-show_entries", "format=duration",
                                      "-of", "default=nw=1:nk=1", movie]))
    assert 15 <= duration < 17, duration
    encode_gif(movie, gif)
    doctor = root / "auto-doctor.png"
    proof.update(date=date.today().isoformat(), macos=platform.mac_ver()[0],
                 capture="ScreenCaptureKit SCStream + SCRecordingOutput", source_seconds=duration,
                 source_sha256=digest(movie), gif_sha256=digest(gif), gif_bytes=gif.stat().st_size,
                 gif=media_info(gif),
                 doctor_sha256=digest(doctor), recipe_sha256=digest(Path("recipes/csv-lens/app.py")))
    (root / "demo.json").write_text(json.dumps(proof, indent=2, ensure_ascii=False) + "\n")
    print(f"Raw duration {duration:.3f}s, GIF {gif.stat().st_size} bytes")
    assert gif.stat().st_size < 2_500_000
    assert proof["gif"]["duration_ms"] == 15_000 and proof["gif"]["frames"] == 300


if __name__ == "__main__":
    build_observer()
    manager = root / "SrcStart.app"
    sp.run([cli, "studio", "--bundle", manager], check=True)
    sp.run(["codesign", "--verify", "--deep", "--strict", manager], check=True)
    with Window("studio", [manager / "Contents/MacOS/srcstart"]) as studio:
        try:
            evidence = record(studio)
            studio.send("doctor")
            time.sleep(0.7)
            page = studio.capture("doctor")
            assert "checks passed" in page["body"] and "/Users/" not in page["body"]
            shutil.copyfile(studio.folder / "doctor.png", root / "auto-doctor.png")
            studio.close()
        finally:
            if recorder and recorder.poll() is None:
                recorder.terminate()
                recorder.wait(timeout=5)
            if state_path(app_id).exists():
                sp.run([cli, "stop", app_id], timeout=5)
    sp.run([cli, "uninstall", app_id, "--purge-data"], check=True)
    assert not list(apps.iterdir()) and not list((home / "run").iterdir())
    encode(evidence)
