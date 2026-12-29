#!/usr/bin/env python3
"""Clicks through the app on an invisible display, with a simulated tablet, and
checks what ends up in the settings file. Nothing reaches the real desktop.

Needs: Xvfb, libXtst, ImageMagick, dbus-run-session, and `cargo build` first.
Usage: scripts/ui-test.py [folder for pictures]
"""
import ctypes, os, shutil, struct, subprocess, sys, tempfile, time, tomllib

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
pictures = sys.argv[1] if len(sys.argv) > 1 else None
box = tempfile.mkdtemp(); display = f":{60 + os.getpid() % 900}"
os.makedirs(box + "/run", mode=0o700); os.mkfifo(box + "/tablet"); pipe = os.open(box + "/tablet", os.O_RDWR)
env = dict(os.environ, XDG_CONFIG_HOME=box, XDG_STATE_HOME=box, XDG_RUNTIME_DIR=box + "/run", T5050_DEVICE=box + "/tablet", T5050_DRY_RUN="1",
           DISPLAY=display, GDK_BACKEND="x11", GSK_RENDERER="cairo", GTK_A11Y="none", GDK_DEBUG="no-portals", ADW_DISABLE_PORTAL="1", GIO_USE_VFS="local",
           ADW_DEBUG_COLOR_SCHEME="prefer-light", HYPRLAND_INSTANCE_SIGNATURE="none")
env.pop("WAYLAND_DISPLAY", None)
quiet = dict(stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
running, failed = [], 0


def check(name, ok):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", name, flush=True)

def settings():
    try: return tomllib.load(open(box + "/t5050/config.toml", "rb"))
    except FileNotFoundError: return {}

def shot(name):
    if pictures: os.makedirs(pictures, exist_ok=True); subprocess.run(["import", "-window", "root", f"{pictures}/{name}.png"], env=env)

try:
    running.append(subprocess.Popen(["Xvfb", display, "-screen", "0", "1040x860x24", "-nolisten", "tcp"], **quiet)); time.sleep(.5)
    running.append(subprocess.Popen([root + "/target/debug/t5050d"], **quiet)); time.sleep(.4)
    running.append(subprocess.Popen(["dbus-run-session", "--", root + "/target/debug/t5050-tablet"], **quiet)); time.sleep(2.5)
    X, T = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXtst.so.6")
    X.XOpenDisplay.restype = ctypes.c_void_p
    d = ctypes.c_void_p(X.XOpenDisplay(display.encode()))

    def move(x, y): T.XTestFakeMotionEvent(d, -1, int(x), int(y), 0); X.XFlush(d); time.sleep(.03)
    def button(b, down): T.XTestFakeButtonEvent(d, b, down, 0); X.XFlush(d); time.sleep(.04)
    def click(x, y, b=1): move(x, y); time.sleep(.08); button(b, 1); button(b, 0); time.sleep(.45)
    def keys(*codes):  # Linux key codes, held together
        for c in codes: T.XTestFakeKeyEvent(d, c + 8, 1, 0); X.XFlush(d); time.sleep(.03)
        for c in reversed(codes): T.XTestFakeKeyEvent(d, c + 8, 0, 0); X.XFlush(d); time.sleep(.03)
        time.sleep(.5)
    def pad(*data): os.write(pipe, bytes([4, *data])); time.sleep(.12)

    check("nothing is written before a change", settings() == {})
    click(333, 176)                                   # the top key, in the picture
    click(772, 700); keys(29, 21)                     # Record, then Ctrl+Y
    check("a recorded shortcut is saved", settings().get("buttons", [""])[0] == "ctrl+y")
    pad(0, 0, 0, 0x40, 0, 0, 0); shot("pressed"); pad(0, 0, 0, 0, 0, 0, 0)
    click(772, 700); keys(29, 42, 50)                 # now it edits button 7
    check("pressing a tablet button picks it", settings()["buttons"][6] == "ctrl+shift+m")
    click(210, 351)                                   # the label for turning the dial clockwise
    shot("dial")
    click(772, 720); keys(27)
    check("the dial's label picks the dial", settings()["dial"]["clockwise"] == "rightbrace")
    click(678, 86)                                    # show the dial's other set
    shot("other-set")

    click(522, 86); time.sleep(.3); shot("add-app")   # Add app, then type a name
    click(517, 140)
    for c in (37, 19, 23, 20, 30): keys(c)            # krita
    keys(28); time.sleep(.3)
    check("an app can be added", [a["app"] for a in settings().get("apps", [])] == ["krita"])
    click(333, 176); shot("in-krita")
    check("other apps keep the shortcut", settings()["buttons"][0] == "ctrl+y" and settings()["apps"][0].get("shortcuts", {}) == {})

    click(456, 27); time.sleep(.3); shot("pen")
    click(421, 131); time.sleep(.2); shot("pen-far")  # the label of the button further up
    for _ in range(9): button(5, 1); button(5, 0)     # scroll down to the curve
    time.sleep(.8); shot("curve")
    curve = lambda: settings().get("pressure", {}).get("curve", [])
    click(520, 330)                                   # the middle of the graph, high up
    check("a click adds a point", len(curve()) == 3 and abs(curve()[1][0] - .5) < .01 and abs(curve()[1][1] - .777) < .02)
    move(520, 330); button(1, 1)
    for i in range(1, 11): move(520 - 13.7 * i, 330 + 13.5 * i)
    button(1, 0); time.sleep(.5); shot("bent")
    check("dragging moves it", len(curve()) == 3 and abs(curve()[1][0] - .25) < .02 and abs(curve()[1][1] - .25) < .03)
    click(383, 465, 3)
    check("a right click removes it", curve() == [[0.0, 0.0], [1.0, 1.0]])
    click(475, 582); time.sleep(.3)
    check("a ready-made curve", len(curve()) == 3 and curve()[1][1] > .5)
finally:
    for p in reversed(running): p.terminate()
    for p in running:
        try: p.wait(3)
        except subprocess.TimeoutExpired: p.kill()
    os.close(pipe); shutil.rmtree(box, ignore_errors=True)
print("all good" if not failed else f"{failed} failed"); sys.exit(bool(failed))
