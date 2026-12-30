#!/usr/bin/env python3
"""Measures how long the driver takes from a tablet report to the input event.

It uses real virtual devices but keeps their events to itself, so nothing
reaches the desktop. Needs access to /dev/uinput and /dev/input.
Usage: scripts/latency.py [seconds]    after `cargo build --release`. T5050D chooses another driver program.
"""
import fcntl, glob, math, os, select, shutil, statistics, struct, subprocess, sys, tempfile, time

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 6
SIZE = struct.calcsize("llHHi")

def nodes(): return {p: open(f"/sys/class/input/{os.path.basename(p)}/device/name").read().strip() for p in glob.glob("/dev/input/event*")}

def measure(mode, smoothing, device):
    box = tempfile.mkdtemp(); os.makedirs(box + "/t5050"); os.mkfifo(box + "/tablet")
    with open(box + "/t5050/config.toml", "w") as f: f.write(f'[touch]\nmode = "{mode}"\n[pen]\nsmoothing = {smoothing}\n')
    pipe = os.open(box + "/tablet", os.O_RDWR); before = set(nodes()); held = {}
    driver = subprocess.Popen([os.environ.get("T5050D", root + "/target/release/t5050d")], stdout=subprocess.DEVNULL,
                              env=dict(os.environ, XDG_RUNTIME_DIR=box, XDG_CONFIG_HOME=box, XDG_STATE_HOME=box, T5050_DEVICE=box + "/tablet"))
    try:
        deadline = time.time() + 5
        while len(held) < 4 and time.time() < deadline:
            for path, name in nodes().items():
                if path not in before and path not in held.values() and name.startswith("T5050") and name != "T5050 Buttons":   # keyd may hold that one, and no keys are sent
                    try: fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
                    except PermissionError: continue
                    fcntl.ioctl(fd, 0x40044590, 1); held[fd] = path          # EVIOCGRAB
            time.sleep(.02)
        if len(held) < 4: sys.exit("could not read the virtual devices")
        listen = next(fd for fd, path in held.items() if nodes()[path] == device); times = []
        for i in range(int(seconds / .006)):
            x, y = 9000 + int(3000 * math.sin(i / 40)), 5000 + int(2000 * math.cos(i / 40))
            tip = mode == "never" and i > 20
            start = time.perf_counter()
            os.write(pipe, bytes([1, 0x11 if tip else 0x10]) + struct.pack("<HHH", x, y, 500 if tip else 0) + b"\0\0")
            if select.select([listen], [], [], .1)[0]: times.append((time.perf_counter() - start) * 1000)
            time.sleep(.003)
            for fd in held:
                try:
                    while os.read(fd, SIZE * 64): pass
                except BlockingIOError: pass
            time.sleep(max(0, .006 - (time.perf_counter() - start)))
        times.sort()
        return f"{len(times)} reports: half within {statistics.median(times):.3f} ms, 99% within {times[int(len(times) * .99)]:.3f} ms, slowest {times[-1]:.3f} ms"
    finally:
        os.write(pipe, bytes([1] + [0] * 9)); time.sleep(.1); driver.terminate(); driver.wait(5); os.close(pipe); shutil.rmtree(box)

print("pointing:          ", measure("always", 0.0, "T5050 Pointer"))
print("drawing, steadied: ", measure("never", 1.0, "T5050 Pen"))
