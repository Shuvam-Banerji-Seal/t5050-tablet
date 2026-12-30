# Contributing

Bug reports and changes are welcome. Reports from other T5050 owners are especially useful, because this has only been tested on one tablet.

## Build

You need Rust 1.92 or newer, plus the GTK 4 and libadwaita development files (`gtk4 libadwaita` on Arch, `libgtk-4-dev libadwaita-1-dev` on Debian and Ubuntu).

```sh
cargo build --release
./install.sh
```

`cargo build -p t5050d` builds only the driver, which needs no GTK.

## Layout

| Folder | What's in it |
|---|---|
| [`crates/t5050-core`](crates/t5050-core) | The report format, the settings, and the engine that turns reports into input. It touches no hardware, so all of it can be tested. |
| [`crates/t5050d`](crates/t5050d) | The driver service: the tablet, the virtual devices, Hyprland, and the socket |
| [`crates/t5050-tablet`](crates/t5050-tablet) | The settings app |
| [`data`](data) | udev rule, service file, icon, menu entry and software centre listing |
| [`docs`](docs) | Guides and screenshots |
| [`packaging`](packaging) | Arch, Debian and tarball packages |
| [`scripts`](scripts) | Tests that need a display, and the script that takes the screenshots |

## Test

```sh
cargo test                    # includes the real driver with a simulated tablet, needs no hardware
cargo clippy --all-targets
scripts/ui-test.py            # clicks through the app on an invisible display
scripts/live-test.py          # tries the pen in a real browser, on Hyprland
scripts/latency.py            # measures the time from a tablet report to the input event
```

`live-test.py` moves your real pointer for about 20 seconds. If you change how the app looks, run `scripts/screenshots.py` to update the pictures.

## Release

1. Change the version in `Cargo.toml` and `packaging/PKGBUILD`, and add it to `CHANGELOG.md` and the `metainfo.xml` file in `data`.
2. Push a tag such as `v1.2.0`. GitHub builds the Debian package and the tarball and adds them to the release.
3. Build the Arch package with `makepkg` from `packaging/PKGBUILD`, and add it to the release.
