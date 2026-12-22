"""Exercise the Studio DOM controls inside the native WKWebView."""
import subprocess as sp
import time
from native_checks import Window, build_observer
from system_checks import apps, assert_gone, cli, fixtures, home, request, root, state, state_path, wait_for

build_observer()
for project in ("py-http-tool","node-web-tool"):
    sp.run([cli,"install",fixtures / project],check=True)


def check_page(win, key, *text):
    time.sleep(0.25)
    data = win.capture(key)
    assert data["title"] == "SrcStart Studio", data
    for snippet in text:
        assert snippet in data["body"], (snippet,data)
    return data


with Window("studio", [cli,"studio"]) as win:
    win.event("studio")
    check_page(win,"library","App library","node-web-tool","py-http-tool")
    win.send("recipes")
    check_page(win,"catalog","IT Tools","Paper","UUID Desk","draw.io")
    win.send("install-paper")
    wait_for(lambda: (apps / "Paper.app/Contents/_CodeSignature/CodeResources").exists(), proc=win.proc)
    time.sleep(0.5)
    win.send("library")
    check_page(win,"installed","Paper","0 running")
    win.send("open-paper")
    try:
        rec=wait_for(lambda:state("paper"),proc=win.proc)
        port=rec["port"]
        assert request(port)[0]==200
        wait_for(lambda: "http://127.0.0.1" in (win.folder / "guest-paper/trace.jsonl").read_text(),proc=win.proc)
        time.sleep(0.8)
        check_page(win,"running","1 running","Stop")
        win.send("stop-paper")
        wait_for(lambda:not state_path("paper").exists(),proc=win.proc)
        wait_for(lambda:sp.run(["ps","-p",str(rec["owner_pid"])],capture_output=True).returncode==1)
        assert_gone([rec["owner_pid"]],port)
    finally:
        if state_path("paper").exists():
            sp.run([cli,"stop","paper"],timeout=6)
    time.sleep(0.7)
    win.send("uninstall-paper")
    check_page(win,"confirmation","Uninstall Paper?")
    win.send("cancel")
    time.sleep(0.2)
    assert (apps / "Paper.app").is_dir()
    win.send("uninstall-paper")
    time.sleep(0.25)
    win.send("remove")
    wait_for(lambda:not (apps / "Paper.app").exists(),proc=win.proc)
    win.send("doctor")
    check_page(win,"checks","checks passed","loopback","webview","disk")
    win.close()

for name in ("py-http-tool","node-web-tool"):
    sp.run([cli,"uninstall",name],check=True)
studio_app=root/"SrcStart.app"
sp.run([cli,"studio","--bundle",studio_app],check=True)
sp.run(["codesign","--verify","--deep","--strict",studio_app],check=True)
assert (studio_app/"Contents/MacOS/srcstart-runner").is_file()
with Window("default", [studio_app / "Contents/MacOS/srcstart"]) as win:
    win.event("studio")
    check_page(win,"empty","No apps installed yet")
    win.close()
assert not list(apps.iterdir())
assert not list((home/"run").iterdir())
print("Studio and default startup, recipe lifecycle, live status and Auto-Doctor: 0 JS/console errors")
