# How it works

`t5050d` runs as your user, not as root. It reads the tablet's raw USB reports, hides the kernel's incomplete version of the tablet, and creates virtual devices in its place:

| Device | Used for |
|---|---|
| T5050 Pen | Drawing, with pressure, both buttons and an eraser |
| T5050 Pointer, T5050 Finger | Tapping, scrolling and selecting outside drawing apps |
| T5050 Buttons | Keyboard shortcuts |
| T5050 Dial | Scrolling and mouse clicks |

If the driver stops, the kernel's basic pen comes back. The app talks to the driver over a socket that only your account can open.

## What the kernel gets wrong

The tablet's firmware has three quirks:

- It declares the pen button nearest the tip as padding, so the kernel drops it.
- It reports the tablet's buttons and dial in a vendor format, which the kernel ignores.
- The pen button further up also reports a touch at full pressure, even with the pen in the air.

## Reports

```text
Report 1, pen:      01 flags Xlo Xhi Ylo Yhi Plo Phi tiltX tiltY
  flags: 01 tip   02 far button   10 in range   20 near-tip button
Report 4, controls: 04 ccw cw dial-press buttons 00 00 00
```

X runs to 17920, Y to 10240 and pressure to 8191. The tilt bytes are always zero. When the tablet connects, the driver sends it feature report `02 10 01`, as the maker's own driver does.

The code for this is in [`protocol.rs`](../crates/t5050-core/src/protocol.rs), with tests that use reports recorded from a real tablet.

## Pressure

Most people use only a small part of the pen's range. The driver remembers how hard your last 40 strokes were and puts full pressure a little above what is usual for you, so one accidental jab changes nothing. It only adjusts between strokes, never during one.

## Permissions

The [udev rule](../data/70-t5050-tablet.rules) gives whoever is logged in at the computer access to this tablet, and to `/dev/uinput`, which programs need to create virtual input devices. Any program you run could then use `/dev/uinput` too.
