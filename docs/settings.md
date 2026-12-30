# Settings file

The app writes `~/.config/t5050/config.toml`. You can also edit it by hand:

```sh
t5050d --check-config               # look for mistakes
```

Changes apply by themselves within a second or two. If the file has a mistake, the driver keeps its previous settings and the app says what is wrong. Anything you leave out keeps its default.

```toml
# Top to bottom
buttons = ["ctrl+z", "ctrl+shift+z", "b", "e", "space", "ctrl", "shift", "run:krita"]

[hold]                  # what button1 to button8 and dial_press do when held down
button1 = "ctrl+z"

[dial]
press = "dial:switch"
clockwise = "ctrl+equal"
counterclockwise = "ctrl+minus"
second_clockwise = "scroll:down"
second_counterclockwise = "scroll:up"
scroll_steps = 1        # how far one click scrolls, up to 20

[pen]
near_tip = "mouse:middle"
far = "monitor:next"
smoothing = 0.0         # 0 is off, 1 is the most

[pressure]
auto = true             # learn how hard you press
lightest = 0            # ignore touches lighter than this, up to 4000
hardest = 8191          # full pressure, used when auto is false
# Your curve: [how hard you press, what apps get], both from 0 to 1
curve = [[0.0, 0.0], [0.3, 0.58], [1.0, 1.0]]

[touch]
mode = "auto"           # act like a finger outside drawing apps, or "never", "always"
drawing_apps = ["krita", "gimp*", "title:excalidraw"]
hold_ms = 600           # hold the pen still this long to right-click. 0 turns it off

[area]                  # millimetres from the tablet's top left corner
x = 0.0
y = 0.0
width = 254.0
height = 152.4
rotation = 0            # the tablet is turned clockwise by 0, 90, 180 or 270 degrees

[screen]
output = "desktop"      # leave it to the desktop. On Hyprland also: "focused", "all", or a monitor name
notices = true          # short messages when a button switches something

[device]
allow_unknown_firmware = false

[[apps]]                # shortcuts that differ in one app. Repeat for more apps.
app = "krita"
shortcuts = { dial_clockwise = "rightbrace", dial_counterclockwise = "leftbrace" }
smoothing = 0.5         # steadying in this app, if it should differ
```

## Actions

| Text | Does |
|---|---|
| `ctrl+shift+z` | Holds these keys for as long as the button is held |
| `scroll:up`, `scroll:down`, `scroll:left`, `scroll:right` | Scrolls one step |
| `mouse:left`, `mouse:right`, `mouse:middle`, `mouse:back`, `mouse:forward` | Clicks |
| `eraser` | Turns the pen into an eraser while held (pen buttons only) |
| `monitor:next` | Moves the focus and the pen to the next monitor (Hyprland) |
| `cover:switch` | Stretches the tablet over just the focused window, then over all monitors, and back. `monitor:next` ends it. (Hyprland) |
| `dial:switch` | Changes the dial to its other set of actions |
| `pen:switch` | Makes the pen draw where it would scroll, and the other way round |
| `pen:precise` | Slows the pen down for detail while held |
| `pen:straight` | Keeps the line straight while held: across, up and down, or at 45 degrees |
| `run:command` | Runs a command |
| *(empty)* | Nothing |

**Keys:** letters, digits, `f1` to `f24`, `ctrl`, `shift`, `alt`, `altgr`, `super`, `space`, `enter`, `tab`, `esc`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `up`, `down`, `left`, `right`, `minus`, `equal`, `leftbrace`, `rightbrace`, `semicolon`, `apostrophe`, `grave`, `backslash`, `comma`, `dot`, `slash`, `kpplus`, `kpminus`, `capslock`, `print`, `mute`, `volumeup`, `volumedown`, `playpause`, `nextsong`, `previoussong`.

Key names go by position on a US keyboard, so on other layouts a key may type something else.

## App names

`drawing_apps` and `app` take window classes, which `hyprctl clients` lists. Capital letters don't matter, `*` at the end matches any ending, and `title:` looks for text in the window's title instead.

## Control names for `[[apps]]`

`button1` to `button8`, `dial_press`, `dial_clockwise`, `dial_counterclockwise`, `dial2_clockwise`, `dial2_counterclockwise`, `pen_near_tip`, `pen_far`. The two `dial2` names are the dial's second set. Put `hold_` in front of `button1` to `button8` or `dial_press` for what holding them does in that app.
