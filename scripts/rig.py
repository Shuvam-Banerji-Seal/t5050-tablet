"""The app on an invisible display, with a simulated tablet. Nothing reaches the
real desktop. Used by ui-test.py and screenshots.py.

Needs Xvfb, libXtst, ImageMagick and dbus-run-session, and `cargo build` first.
"""
import ctypes, itertools, os, shutil, struct, subprocess, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WIDTH, HEIGHT = 1040, 860
_numbers = itertools.count(60 + os.getpid() % 900)


class Rig:
    def __init__(self, settings="", theme="light", page="buttons", service=False):
        self.box = tempfile.mkdtemp()
        self.display = f":{next(_numbers)}"
        self.running = []
        os.makedirs(self.box + "/run", mode=0o700)
        os.makedirs(self.box + "/t5050")
        self.settings_file = self.box + "/t5050/config.toml"
        if settings:
            with open(self.settings_file, "w") as f: f.write(settings)
        os.mkfifo(self.box + "/tablet")
        self.pipe = os.open(self.box + "/tablet", os.O_RDWR)
        self.env = dict(
            os.environ, XDG_CONFIG_HOME=self.box, XDG_STATE_HOME=self.box, XDG_RUNTIME_DIR=self.box + "/run",
            T5050_DEVICE=self.box + "/tablet", T5050_DRY_RUN="1", T5050_PAGE=page, HYPRLAND_INSTANCE_SIGNATURE="none",
            DISPLAY=self.display, GDK_BACKEND="x11", GSK_RENDERER="cairo", GTK_A11Y="none", GDK_DEBUG="no-portals",
            ADW_DISABLE_PORTAL="1", ADW_DEBUG_COLOR_SCHEME=f"prefer-{theme}", GIO_USE_VFS="local")
        self.env.pop("WAYLAND_DISPLAY", None)
        # The app must never reach the real service from here.
        os.makedirs(self.box + "/bin")
        with open(self.box + "/bin/systemctl", "w") as f:
            f.write("#!/bin/sh\n" + ("echo LoadState=loaded; echo UnitFileState=enabled; echo Restart=always\n" if service else "exit 1\n"))
        os.chmod(self.box + "/bin/systemctl", 0o755)
        self.env["PATH"] = self.box + "/bin:" + os.environ["PATH"]

    def __enter__(self):
        self._start("Xvfb", self.display, "-screen", "0", f"{WIDTH}x{HEIGHT}x24", "-nolisten", "tcp")
        time.sleep(.5)
        self._start(ROOT + "/target/debug/t5050d")
        time.sleep(.4)
        self._start("dbus-run-session", "--", ROOT + "/target/debug/t5050-tablet")
        time.sleep(2.5)
        x11 = ctypes.CDLL("libX11.so.6")
        x11.XOpenDisplay.restype = ctypes.c_void_p
        self._x, self._test = x11, ctypes.CDLL("libXtst.so.6")
        self._d = ctypes.c_void_p(x11.XOpenDisplay(self.display.encode()))
        return self

    def __exit__(self, *_):
        for p in reversed(self.running): p.terminate()
        for p in self.running:
            try: p.wait(3)
            except subprocess.TimeoutExpired: p.kill()
        os.close(self.pipe)
        shutil.rmtree(self.box, ignore_errors=True)

    def _start(self, *command):
        self.running.append(subprocess.Popen(command, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))

    # The mouse and the keyboard

    def move(self, x, y):
        self._test.XTestFakeMotionEvent(self._d, -1, int(x), int(y), 0); self._x.XFlush(self._d); time.sleep(.03)

    def button(self, number, down):
        self._test.XTestFakeButtonEvent(self._d, number, down, 0); self._x.XFlush(self._d); time.sleep(.04)

    def click(self, x, y, number=1):
        self.move(x, y); time.sleep(.08); self.button(number, 1); self.button(number, 0); time.sleep(.45)

    def scroll(self, steps):
        for _ in range(steps): self.button(5, 1); self.button(5, 0)
        time.sleep(.8)

    def keys(self, *codes):
        """Holds Linux key codes together, then lets go."""
        for c in codes: self._test.XTestFakeKeyEvent(self._d, c + 8, 1, 0); self._x.XFlush(self._d); time.sleep(.03)
        for c in reversed(codes): self._test.XTestFakeKeyEvent(self._d, c + 8, 0, 0); self._x.XFlush(self._d); time.sleep(.03)
        time.sleep(.5)

    # The tablet

    def pad(self, *data):
        os.write(self.pipe, bytes([4, *data])); time.sleep(.12)

    def pen(self, x, y, pressure=0, flags=0):
        """Positions run from 0 to 1. The flags are those of the tablet's pen report."""
        os.write(self.pipe, bytes([1, 0x10 | flags | (pressure > 0)]) + struct.pack("<HHH", int(x * 17920), int(y * 10240), int(pressure)) + b"\0\0")
        time.sleep(.012)

    def shot(self, path):
        subprocess.run(["import", "-window", "root", path], env=self.env, check=True)
