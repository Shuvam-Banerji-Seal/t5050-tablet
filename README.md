# T5050 Tablet

Linux driver and settings app for the **Cyberwolf T5050** graphics tablet (USB ID `0ed1:7821`, which shows up as "BYX Tablet Device").

Without it, Linux only sees a basic pen: one pen button is missing, the other one draws a full-pressure blot, and the tablet's eight buttons and dial do nothing.

![The Buttons page shows the tablet, with the shortcut of each button next to it](docs/buttons.png)

## What it does

- **Buttons and dial:** give each one a keyboard shortcut, scrolling, a mouse click or a command. Press a button on the tablet to pick it in the app. The dial holds two sets of actions, and pressing it switches between them: zoom and scroll, to begin with.
- **Shortcuts per app:** change any of them for a single app, such as brush size on the dial in Krita. *(Hyprland)*
- **Pen buttons:** both work, as right or middle click, eraser, shortcut or command, or to jump to the next monitor.
- **Tap and scroll:** outside drawing apps, the pen works like a finger on a phone. Tap to click, drag to scroll with momentum, hold still to right-click, and hold the button nearest the tip while dragging to select text. In drawing apps it draws. *(Automatic on Hyprland, by hand elsewhere)*
- **Pressure:** draw your own pressure curve with up to ten points, or start from a ready-made one. The driver learns how hard you usually press, or uses a range you measure.
- **Steady lines:** smooths slow, careful strokes without making quick ones lag.
- **Area:** use part of the tablet, match the screen's shape so circles stay round, or turn the tablet for left-handed use.
- **Screen:** choose a monitor, or follow the focused one. *(Hyprland. Other desktops have their own tablet settings.)*
- **Try it:** a page to draw on that shows the pressure apps receive.

| Pen | Area | Try it |
|---|---|---|
| ![The pen with its two buttons, and the settings for tapping and scrolling](docs/pen.png) | ![Choosing which part of the tablet to use](docs/area.png) | ![A line that thickens with pressure](docs/draw.png) |

## Install

Download a file from the [latest release](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/releases/latest).

**Arch Linux**

```sh
sudo pacman -U t5050-tablet-*.pkg.tar.zst
systemctl --user enable --now t5050
```

**Ubuntu 24.04 or newer, Debian 13 or newer**

```sh
sudo apt install ./t5050-tablet_*_amd64.deb
systemctl --user enable --now t5050
```

**Other distributions** with GTK 4.14 and libadwaita 1.5 or newer

```sh
tar xf t5050-tablet-*-linux-x86_64.tar.gz
cd t5050-tablet-*/
./install.sh
```

The installer puts the programs in `~/.local` and asks for `sudo` once, to let your account read the tablet. `./install.sh --uninstall` removes everything except your settings.

Then open **T5050 Tablet** from your app menu. If the tablet was already plugged in and nothing happens, unplug it and plug it back in.

## Settings file

The app writes `~/.config/t5050/config.toml`, which you can also edit by hand. Apply changes with `systemctl --user reload t5050`, and check them with `t5050d --check-config`.

```toml
# Top to bottom
buttons = ["ctrl+z", "ctrl+shift+z", "b", "e", "space", "ctrl", "shift", "run:krita"]

[dial]
press = "dial:switch"
clockwise = "ctrl+equal"
counterclockwise = "ctrl+minus"
second_clockwise = "scroll:down"
second_counterclockwise = "scroll:up"

[pen]
near_tip = "mouse:middle"
far = "monitor:next"
smoothing = 0.0         # 0 to 1

[pressure]
auto = true             # learn how hard you press
# Your curve: [how hard you press, what apps get], both from 0 to 1
curve = [[0.0, 0.0], [0.3, 0.58], [1.0, 1.0]]

[touch]
mode = "auto"           # or "never", "always"
drawing_apps = ["krita", "gimp*", "title:excalidraw"]

[screen]
output = "desktop"      # on Hyprland also: focused, all, or a monitor name

[[apps]]
app = "krita"
shortcuts = { dial_clockwise = "rightbrace", dial_counterclockwise = "leftbrace" }
```

An action is one of:

| Text | Does |
|---|---|
| `ctrl+shift+z` | Holds these keys for as long as the button is held |
| `scroll:up`, `down`, `left`, `right` | Scrolls one step |
| `mouse:left`, `right`, `middle`, `back`, `forward` | Clicks |
| `eraser` | Turns the pen into an eraser while held (pen buttons only) |
| `monitor:next` | Moves the focus and the pen to the next monitor (Hyprland) |
| `dial:switch` | Changes the dial to its other set of actions |
| `pen:switch` | Makes the pen draw where it would scroll, and the other way round |
| `run:command` | Runs a command |
| *(empty)* | Nothing |

App names are window classes, which `hyprctl clients` lists. `*` at the end matches any ending, and `title:` looks for text in the window's title.

## If something is wrong

- **See what the driver says:** `systemctl --user status t5050`
- **See the tablet's raw signals:** `t5050d --dump`, then press things
- **"This tablet shares the T5050's USB ID but works differently":** several tablets, including Bosto pen displays, use the same ID. The driver leaves them alone. If yours is a T5050 with newer firmware, [open an issue](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/issues) with the `--dump` output. To try it anyway, add `allow_unknown_firmware = true` under `[device]`.
- **Pressure only works in some places:** the app you draw in has to support tablets. Krita, GIMP and Inkscape do. Many websites don't.
- **The pen scrolls where you want to draw:** add the app under Pen, Drawing apps.

## How it works

`t5050d` runs as your user, not as root. It reads the tablet's raw USB reports, hides the kernel's incomplete version of the tablet, and creates a virtual pen, touchscreen, mouse and keyboard in its place. If it stops, the kernel's basic pen comes back. The app talks to it over a socket that only your account can open.

The udev rule gives whoever is logged in at the computer access to this tablet and to `/dev/uinput`, which programs need to create virtual input devices. Any program you run could then use `/dev/uinput` too.

## Development

You need Rust 1.92 or newer, plus the GTK 4 and libadwaita development files (`gtk4 libadwaita` on Arch, `libgtk-4-dev libadwaita-1-dev` on Debian and Ubuntu).

```sh
cargo build --release && ./install.sh
```

| Folder | What's in it |
|---|---|
| `crates/t5050-core` | The [report format](crates/t5050-core/src/protocol.rs), the settings, and the engine that turns reports into input. No hardware access, so all of it can be tested. |
| `crates/t5050d` | The driver service: the tablet, the virtual devices, Hyprland, and the socket |
| `crates/t5050-tablet` | The settings app |
| `data` | udev rule, service file, icon and menu entry |
| `packaging` | Arch, Debian and tarball packages |
| `scripts` | Tests that need a display, and the script that takes the pictures above |

- `cargo test` includes runs of the real driver against a simulated tablet, so it needs no hardware.
- `cargo build -p t5050d` builds only the driver, which needs no GTK.
- `scripts/ui-test.py` clicks through the app on an invisible display.
- `scripts/live-test.py` tries the pen in a real browser on Hyprland.

## Limits

- Tested on one T5050, on Arch Linux with Hyprland.
- Tilt isn't supported. The tablet never reported any.
- The pen works between the corner marks printed on the tablet, not beyond them.

This is an unofficial project, not made or endorsed by Cyberwolf. [MIT licensed](LICENSE).
