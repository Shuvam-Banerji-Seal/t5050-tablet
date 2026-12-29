# T5050 Tablet

Linux driver and settings app for the **Cyberwolf T5050** graphics tablet (USB ID `0ed1:7821`, which shows up as "BYX Tablet Device").

Without it, Linux only sees a basic pen: one pen button is missing, the other one draws a full-pressure blot, and the tablet's eight buttons and dial do nothing.

![The Buttons page shows the tablet with a shortcut on each button](docs/buttons.png)

## What it does

- **Buttons and dial:** give each one a keyboard shortcut, scrolling, a mouse click or a command. Press a button on the tablet to pick it in the app.
- **Pen buttons:** both work, as right or middle click, eraser, shortcut or command.
- **Pressure:** learns how hard you press, or uses a range you measure. You can make it softer or firmer and ignore stray touches.
- **Area:** use part of the tablet, match the screen's shape so circles stay round, or turn the tablet for left-handed use.
- **Screen:** on Hyprland, choose a monitor or follow the focused one. On other desktops, use their own tablet settings.
- **Try it:** a page to draw on that shows the pressure apps receive.

| Pen | Area | Try it |
|---|---|---|
| ![The pressure curve and its settings](docs/pen.png) | ![Choosing which part of the tablet to use](docs/area.png) | ![A line that thickens with pressure](docs/draw.png) |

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

## Build it yourself

You need Rust 1.92 or newer, plus the GTK 4 and libadwaita development files (`gtk4 libadwaita` on Arch, `libgtk-4-dev libadwaita-1-dev` on Debian and Ubuntu).

```sh
cargo build --release
./install.sh
```

`cargo build --release --no-default-features` builds only the driver, which needs no GTK. `cargo test` runs the real driver against a simulated tablet, so it needs no hardware.

## Settings file

The app writes `~/.config/t5050/config.toml`, which you can also edit by hand. Apply changes with `systemctl --user reload t5050`.

```toml
# Top to bottom
buttons = ["ctrl+z", "ctrl+shift+z", "b", "e", "space", "ctrl", "shift", "run:krita"]

[dial]
press = "ctrl+0"
clockwise = "scroll:up"
counterclockwise = "scroll:down"

[pen]
near_tip = "mouse:middle"
far = "eraser"
smoothing = 0.0         # 0 to 1

[pressure]
auto = true             # learn the hardest press
softness = 0.0          # -1 firm, 1 soft

[screen]
output = "desktop"      # on Hyprland also: focused, all, or a monitor name
```

## If something is wrong

- **See what the driver says:** `systemctl --user status t5050`
- **See the tablet's raw signals:** `t5050d --dump`, then press things
- **"This tablet shares the T5050's USB ID but works differently":** several tablets, including Bosto pen displays, use the same ID. The driver leaves them alone. If yours is a T5050 with newer firmware, [open an issue](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/issues) with the `--dump` output. To try it anyway, add `allow_unknown_firmware = true` under `[device]`.
- **Pressure only works in some places:** the app you draw in has to support tablets. Krita, GIMP and Inkscape do. Many websites don't.

## How it works

`t5050d` runs as your user, not as root. It reads the tablet's raw USB reports, hides the kernel's incomplete version of the tablet, and creates a virtual pen, keyboard and mouse in its place. If it stops, the kernel's basic pen comes back. The app talks to it over a socket that only your account can open.

The udev rule gives whoever is logged in at the computer access to this tablet and to `/dev/uinput`, which programs need to create virtual input devices. Any program you run could then use `/dev/uinput` too.

[`src/protocol.rs`](src/protocol.rs) documents the tablet's report format.

## Limits

- Tested on one T5050, on Arch Linux with Hyprland.
- Tilt isn't supported. The tablet never reported any.
- There is one set of shortcuts, not one per app.

This is an unofficial project, not made or endorsed by Cyberwolf. [MIT licensed](LICENSE).
