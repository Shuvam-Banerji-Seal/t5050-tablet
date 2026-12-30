<div align="center">

<img src="data/io.github.shuvam_banerji_seal.T5050Tablet.svg" width="112" alt="">

# T5050 Tablet

Linux driver and settings app for the **Cyberwolf T5050** graphics tablet

[![Build](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/actions/workflows/build.yml/badge.svg)](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/Shuvam-Banerji-Seal/t5050-tablet)](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

[Install](#install) | [Settings](docs/settings.md) | [Troubleshooting](docs/troubleshooting.md) | [How it works](docs/how-it-works.md) | [Changelog](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/buttons-dark.png">
  <img src="docs/screenshots/buttons.png" width="820" alt="The Buttons page shows the tablet, with the shortcut of each button next to it">
</picture>

</div>

Without it, Linux only sees a basic pen: one pen button is missing, the other one draws a full-pressure blot, and the tablet's eight buttons and dial do nothing. The tablet shows up as "BYX Tablet Device", USB ID `0ed1:7821`.

## Features

<table>
<tr>
<td width="50%"><img src="docs/screenshots/per-app.png" alt="Shortcuts that differ in Krita are shown in blue"></td>
<td>

### Buttons and dial

Give each one a keyboard shortcut, a mouse click, scrolling or a command. Press a button on the tablet to pick it in the app.

The dial holds two sets of actions, and pressing it switches between them: zoom and scroll, to begin with.

Buttons can do something else when held down, and any of this can differ in a single app, such as brush size on the dial in Krita.\*

</td>
</tr>
<tr>
<td>

### Pen

Both pen buttons work, as a click, eraser, shortcut or command, or to jump to the next monitor.\*

Outside drawing apps, the pen works like a finger on a phone:\* tap to click, drag to scroll with momentum, hold still to right-click. Hold the button nearest the tip while dragging to select text.

</td>
<td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/pen-dark.png"><img src="docs/screenshots/pen.png" alt="The pen with its two buttons, and the settings for tapping and scrolling"></picture></td>
</tr>
<tr>
<td><img src="docs/screenshots/pressure.png" alt="A pressure curve with four points"></td>
<td>

### Pressure

Even the lightest touch draws. Bend your own curve with up to ten points, or start from a ready-made one. The driver learns how hard you usually press, or uses a range you measure.

</td>
</tr>
<tr>
<td>

### Area and screen

Line up the tablet's printed corners with the screen by touching them. Use part of the tablet, match the screen's shape so circles stay round, or turn the tablet for left-handed use.

Tie the pen to one monitor, or let it follow the focused one.\* A button can also stretch the whole tablet over just the focused window, then over all monitors.\*

</td>
<td><img src="docs/screenshots/area.png" alt="Choosing which part of the tablet to use"></td>
</tr>
<tr>
<td><img src="docs/screenshots/try-it.png" alt="A branch with leaves, drawn in lines that get thicker with pressure"></td>
<td>

### Try it

A page to draw on that shows the pressure apps receive. If it works here, it works in other apps that support tablets.

</td>
</tr>
<tr>
<td>

### Steady hand

Takes the trembling out of your lines while keeping the shape of small letters. A button can also slow the pen for detail, or keep lines straight, while you hold it.

</td>
<td><img src="docs/screenshots/steady.png" alt="The same shaky handwriting, first as it is and then steadied"></td>
</tr>
<tr>
<td><img src="docs/screenshots/driver.png" alt="Switches for starting at login and starting again after a problem"></td>
<td>

### Always there

The driver starts when you log in, and starts again by itself if it ever stops or freezes. The Driver page has the switches, a repair button, and a way to save your settings.

</td>
</tr>
</table>

\* Needs Hyprland, which tells the driver about windows and monitors. On other desktops, tapping and scrolling can be switched by hand, and the desktop's own tablet settings choose the monitor.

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

## Good to know

- Tested on one T5050, on Arch Linux with Hyprland.
- The pen works between the corner marks printed on the tablet, not beyond them.
- Tilt isn't supported. The tablet never reported any.

To build it yourself or help out, see [Contributing](CONTRIBUTING.md).

This is an unofficial project, not made or endorsed by Cyberwolf. [MIT licensed](LICENSE).
