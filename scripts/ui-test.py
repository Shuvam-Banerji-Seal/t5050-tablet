#!/usr/bin/env python3
"""Clicks through the app on an invisible display and checks what ends up in the
settings file. See rig.py for what it needs.

Usage: scripts/ui-test.py [folder for pictures]
"""
import os, sys, time, tomllib
from rig import Rig

pictures = sys.argv[1] if len(sys.argv) > 1 else None
failed = 0


def check(name, ok):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", name, flush=True)

def settings():
    try: return tomllib.load(open(rig.settings_file, "rb"))
    except FileNotFoundError: return {}

def shot(name):
    if pictures: os.makedirs(pictures, exist_ok=True); rig.shot(f"{pictures}/{name}.png")


with Rig() as rig:
    check("nothing is written before a change", settings() == {})
    rig.click(333, 176)                                   # the top key, in the picture
    rig.click(772, 700); rig.keys(29, 21)                     # Record, then Ctrl+Y
    check("a recorded shortcut is saved", settings().get("buttons", [""])[0] == "ctrl+y")
    rig.pad(0, 0, 0, 0x40, 0, 0, 0); shot("pressed"); rig.pad(0, 0, 0, 0, 0, 0, 0)
    rig.click(772, 700); rig.keys(29, 42, 50)                 # now it edits button 7
    check("pressing a tablet button picks it", settings()["buttons"][6] == "ctrl+shift+m")
    rig.click(210, 351)                                   # the label for turning the dial clockwise
    shot("dial")
    rig.click(772, 720); rig.keys(27)
    check("the dial's label picks the dial", settings()["dial"]["clockwise"] == "rightbrace")
    rig.click(678, 86)                                    # show the dial's other set
    shot("other-set")

    rig.click(522, 86); time.sleep(.3); shot("add-app")   # Add app, then type a name
    rig.click(517, 140)
    for c in (37, 19, 23, 20, 30): rig.keys(c)            # krita
    rig.keys(28); time.sleep(.3)
    check("an app can be added", [a["app"] for a in settings().get("apps", [])] == ["krita"])
    rig.click(333, 176); shot("in-krita")
    check("other apps keep the shortcut", settings()["buttons"][0] == "ctrl+y" and settings()["apps"][0].get("shortcuts", {}) == {})

    rig.click(396, 27); time.sleep(.3); shot("pen")
    rig.click(421, 131); time.sleep(.2); shot("pen-far")  # the label of the button further up
    rig.scroll(12)                                        # down to the curve
    shot("curve")
    curve = lambda: settings().get("pressure", {}).get("curve", [])
    rig.click(520, 330)                                   # the middle of the graph, high up
    check("a click adds a point", len(curve()) == 3 and abs(curve()[1][0] - .5) < .01 and abs(curve()[1][1] - .777) < .02)
    rig.move(520, 330); rig.button(1, 1)
    for i in range(1, 11): rig.move(520 - 13.7 * i, 330 + 13.5 * i)
    rig.button(1, 0); time.sleep(.5); shot("bent")
    check("dragging moves it", len(curve()) == 3 and abs(curve()[1][0] - .25) < .02 and abs(curve()[1][1] - .25) < .03)
    rig.click(383, 465, 3)
    check("a right click removes it", curve() == [[0.0, 0.0], [1.0, 1.0]])
    rig.click(475, 582); time.sleep(.3)
    check("a ready-made curve", len(curve()) == 3 and curve()[1][1] > .5)
    rig.click(690, 787); shot("steady-in-krita")      # the slider, while Krita's shortcuts are chosen
    check("steadiness can differ in one app", settings()["apps"][0].get("smoothing", 0) > .3 and settings()["pen"]["smoothing"] == 0)

with Rig(settings='[hold]\nbutton1 = "f5"\n') as rig:
    rig.scroll(9); shot("hold")
    rig.click(739, 750); rig.keys(29, 48)             # Record in the second group, then Ctrl+B
    check("holding gets its own shortcut", settings()["hold"] == {"button1": "ctrl+b"} and settings()["buttons"][0] == "ctrl+z")

with Rig(page="area") as rig:
    rig.click(276, 506)                               # Line up the corners
    def touch(x, y):
        for _ in range(25): rig.pen(x, y, 200)
        for _ in range(5): rig.pen(x, y)
        time.sleep(.4)
    touch(.02, .03); shot("corner"); touch(.97, .95); shot("lined-up")
    a = settings().get("area", {})
    check("two touches line up the area", abs(a.get("x", 0) - 5.08) < .1 and abs(a.get("y", 0) - 4.57) < .1 and abs(a["width"] - 241.3) < .2 and abs(a["height"] - 140.2) < .2)

print("all good" if not failed else f"{failed} failed")
sys.exit(bool(failed))
