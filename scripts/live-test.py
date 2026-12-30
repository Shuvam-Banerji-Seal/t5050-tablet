#!/usr/bin/env python3
"""Tries the pen in a real browser on the real desktop, with a simulated tablet.

For Hyprland. It opens a throwaway browser window and moves the real pointer for
about 20 seconds, so leave the mouse alone. Before every touch it checks that
the pointer is over its own window, and stops if it isn't.
Usage: scripts/live-test.py [zen-browser|chromium|...]    after `cargo build`
T5050D chooses another driver program to test.
"""
import http.server, json, os, shutil, signal, struct, subprocess, sys, tempfile, threading, time

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
browser = sys.argv[1] if len(sys.argv) > 1 else "chromium"
TITLE = "t5050-live-test"
PAGE = (f"<!doctype html><meta charset=utf-8><title>{TITLE}</title><body style='font:20px/1.7 sans-serif;margin:30px'>"
        + "".join(f"<p>Paragraph {i}. The quick brown fox jumps over the lazy dog while seven wizards quietly judge the match.</p>" for i in range(120)) + """
<script>const L=(k,v)=>fetch('/log',{method:'POST',body:JSON.stringify([k,v])});let s=0,c=0;
addEventListener('scroll',()=>{clearTimeout(s);s=setTimeout(()=>L('scroll',Math.round(scrollY)),120)});
addEventListener('click',e=>L('click',e.detail));addEventListener('auxclick',e=>L('aux',e.button));
addEventListener('pointerdown',e=>{if(e.pointerType=='pen')L('down',e.pressure)},{passive:true});
addEventListener('contextmenu',e=>{e.preventDefault();L('menu',1)});
document.addEventListener('selectionchange',()=>{clearTimeout(c);c=setTimeout(()=>L('selected',String(getSelection())),150)});L('ready',1)</script>""").encode()
log, failed = [], 0

class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self): self.send_response(200); self.send_header("Content-Type", "text/html"); self.end_headers(); self.wfile.write(PAGE)
    def do_POST(self): log.append(json.loads(self.rfile.read(int(self.headers["Content-Length"])))); self.send_response(204); self.end_headers()
    def log_message(self, *_): pass

def hypr(*a): return json.loads(subprocess.check_output(["hyprctl", *a, "-j"]))
def report(flags, x, y, p=0):
    rx, ry = (x - mon["x"]) / mon["width"] * mon["scale"] * 17920, (y - mon["y"]) / mon["height"] * mon["scale"] * 10240
    os.write(pipe, bytes([1, flags]) + struct.pack("<HHH", int(rx), int(ry), p) + b"\0\0"); time.sleep(.008)
def over(x, y):
    report(0x10, x, y); report(0x10, x + 1, y); time.sleep(.12)
    c, title = hypr("cursorpos"), hypr("activewindow").get("title", "")
    if abs(c["x"] - x) > 12 or abs(c["y"] - y) > 12 or TITLE not in title: sys.exit(f"the pen is at {c}, not {(round(x), round(y))}, over {title!r}; stopping")
def check(name, ok, wait=.9):
    global failed
    time.sleep(wait); seen = [tuple(e) for e in log]; log.clear(); good = ok(seen); failed += not good
    print("ok  " if good else "FAIL", name, "" if good else seen, flush=True)

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page); threading.Thread(target=server.serve_forever, daemon=True).start()
run = os.environ["XDG_RUNTIME_DIR"]
box, profile = tempfile.mkdtemp(prefix="t5", dir=run), tempfile.mkdtemp()   # socket paths must stay short
os.symlink(run + "/hypr", box + "/hypr"); os.makedirs(box + "/t5050"); open(box + "/t5050/config.toml", "w").write('[screen]\noutput = "focused"\n')
os.mkfifo(box + "/tablet"); pipe = os.open(box + "/tablet", os.O_RDWR)
driver = subprocess.Popen([os.environ.get("T5050D", root + "/target/debug/t5050d")], env=dict(os.environ, XDG_RUNTIME_DIR=box, XDG_CONFIG_HOME=box, XDG_STATE_HOME=box, T5050_DEVICE=box + "/tablet"))
url = f"http://127.0.0.1:{server.server_port}/"
args = ["--no-remote", "--profile", profile, url] if "zen" in browser or "firefox" in browser else [f"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check", f"--app={url}"]
window = subprocess.Popen([browser, *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(80):
        time.sleep(.15)
        if ["ready", 1] in log and any(TITLE in c["title"] for c in hypr("clients")): break
    time.sleep(1.3); log.clear()
    win = next(c for c in hypr("clients") if TITLE in c["title"]); mon = next(m for m in hypr("monitors") if m["id"] == win["monitor"])
    x = win["at"][0] + win["size"][0] * .45
    y = lambda f: win["at"][1] + win["size"][1] * f
    over(x, y(.5))
    for _ in range(8): report(0x11, x, y(.5), 300)
    report(0x10, x, y(.5)); check("a tap clicks", lambda s: ("click", 1) in s)
    over(x, y(.8))
    for i in range(65): report(0x11, x, y(.8 - .5 * min(i, 40) / 40), 300)
    report(0x10, x, y(.3)); moved = win["size"][1] * .5
    check("a drag scrolls as far as the pen moved", lambda s: any(k == "scroll" and .8 * moved < v < 1.1 * moved for k, v in s))
    over(x, y(.8))
    for i in range(12): report(0x11, x, y(.8 - .5 * i / 12), 300)
    report(0x10, x, y(.32)); check("a flick keeps going", lambda s: any(k == "scroll" and v > 2 * moved for k, v in s), 4.5)
    over(x - 100, y(.5)); report(0x30, x - 100, y(.5)); time.sleep(.1)
    for i in range(40): report(0x31, x - 100 + 200 * i / 40, y(.5) + i * 1.5, 300)   # slanted, to cross some text
    report(0x30, x + 100, y(.5) + 60); report(0x10, x + 100, y(.5) + 60)
    check("the near-tip button selects text", lambda s: any(k == "selected" and len(v) > 5 for k, v in s) and not any(k == "scroll" for k, _ in s))
    over(x, y(.4))
    for _ in range(95): report(0x11, x, y(.4), 300)
    report(0x10, x, y(.4)); check("holding still opens the menu", lambda s: ("menu", 1) in s)

    # Now as a pen that draws, for someone who sometimes presses very hard.
    open(box + "/t5050/config.toml", "w").write('[screen]\noutput = "focused"\n[touch]\nmode = "never"\n')
    driver.send_signal(signal.SIGHUP); time.sleep(.3); over(x, y(.5))
    for peak in [7000, 300, 500, 6500, 400, 350, 8000, 450, 300, 7500, 400, 500]:
        for i in range(16): report(0x11, x + i * 3, y(.5), int(peak * (1 - abs(i - 8) / 9)))
        report(0x10, x + 48, y(.5))
    time.sleep(.5); log.clear(); felt = {}
    for force in (6, 12, 25, 50, 100, 200, 400):
        over(x, y(.45))
        for i in range(10): report(0x11, x + i * 4, y(.45), force)
        report(0x10, x + 40, y(.45)); time.sleep(.3)
        felt[force] = [v for k, v in log if k == "down"]; log.clear()
    print("    raw touch force and what the app felt:", {k: round(v[0], 3) if v else "nothing" for k, v in felt.items()})
    check("the lightest touches draw", lambda _: all(felt.values()), 0)
finally:
    os.write(pipe, bytes([1] + [0] * 9)); time.sleep(.1); driver.terminate(); window.terminate(); driver.wait(5)
    try: window.wait(5)
    except subprocess.TimeoutExpired: window.kill()
    os.close(pipe); shutil.rmtree(box); shutil.rmtree(profile, ignore_errors=True)
print("all good" if not failed else f"{failed} failed"); sys.exit(bool(failed))
