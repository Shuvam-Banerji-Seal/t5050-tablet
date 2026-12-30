#!/usr/bin/env python3
"""Takes the pictures in docs/screenshots, except try-it.png and steady.png, which need a real
desktop. See rig.py for what it needs.

Usage: scripts/screenshots.py [folder]
"""
import math, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from rig import HEIGHT, ROOT, WIDTH, Rig

out = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else ROOT + "/docs/screenshots"
KRITA = """
[[apps]]
app = "krita"
shortcuts = { button3 = "f5", button4 = "e", dial_clockwise = "rightbrace", dial_counterclockwise = "leftbrace", dial_press = "ctrl+0" }
"""
CURVE = "[pressure]\ncurve = [[0.0, 0.0], [0.22, 0.12], [0.55, 0.72], [1.0, 1.0]]\n"


def frame(rig, name):
    """Saves the window with round corners and a soft shadow, in place of the bare display around it."""
    raw, w, h = f"{rig.box}/{name}.png", WIDTH - 10, HEIGHT - 10
    rig.shot(raw)
    subprocess.run(["magick", raw, "-crop", f"{w}x{h}+5+5", "+repage",
                    "(", "+clone", "-alpha", "extract", "-fill", "black", "-colorize", "100", "-fill", "white", "-draw", f"roundrectangle 0,0 {w-1},{h-1} 14,14", ")",
                    "-alpha", "off", "-compose", "CopyOpacity", "-composite", "-compose", "over",
                    "(", "+clone", "-background", "black", "-shadow", "38x18+0+10", ")", "+swap",
                    "-background", "none", "-layers", "merge", "+repage", "-strip", "-define", "png:compression-level=9", f"{out}/{name}.png"], check=True)

def stroke(rig, first=0, last=130):
    for i in range(first, last):
        t = i / 130
        rig.pen(.145 + .715 * t, .51 + .29 * math.sin(t * 9) * (1 - t * .35), 150 + 560 * abs(math.sin(t * 7)))

def buttons(theme, name):
    with Rig(theme=theme) as rig:
        stroke(rig); rig.pad(0, 0, 0, 4, 0, 0, 0)
        stroke(rig, 130, 134)
        frame(rig, name)

def per_app():
    with Rig(settings=KRITA) as rig:
        rig.click(400, 86); rig.keys(108); rig.keys(28)       # the second entry of the list
        time.sleep(.5)                                       # the list takes a moment to close
        rig.click(240, 351); rig.move(700, 830); time.sleep(.3)
        frame(rig, "per-app")

def pen(theme, name):
    with Rig(theme=theme, page="pen") as rig:
        rig.click(421, 131)
        for _ in range(6): rig.pen(.5, .5, 300)
        frame(rig, name)

def pressure():
    with Rig(settings=CURVE, page="pen") as rig:
        rig.move(520, 600); rig.scroll(12)
        for _ in range(6): rig.pen(.5, .5, 470)
        frame(rig, "pressure")

def area():
    with Rig(settings="[area]\nx = 20.0\ny = 6.0\nwidth = 200.0\nheight = 112.5\n", page="area") as rig:
        for _ in range(6): rig.pen(.62, .34)
        frame(rig, "area")

def driver():
    # The service belongs to the real desktop, so this only pretends to have one.
    with Rig(page="driver", service=True) as rig: frame(rig, "driver")


os.makedirs(out, exist_ok=True)
jobs = [(buttons, "light", "buttons"), (buttons, "dark", "buttons-dark"), (per_app,), (pen, "light", "pen"), (pen, "dark", "pen-dark"), (pressure,), (area,), (driver,)]
with ThreadPoolExecutor(4) as pool:
    for job in [pool.submit(f, *args) for f, *args in jobs]: job.result()
print("\n".join(sorted(os.listdir(out))))
