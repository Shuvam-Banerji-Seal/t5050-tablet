# Troubleshooting

Start with what the driver says:

```sh
systemctl --user status t5050
```

**The app says the driver isn't running.** Choose "Start driver" in the app, or run `systemctl --user enable --now t5050`. The Driver page has the switch for starting it at every login.

**"Your account can't read the tablet yet."** Choose "Allow access" in the app, which installs the [udev rule](../data/70-t5050-tablet.rules). If nothing changes, unplug the tablet and plug it back in.

**"This tablet shares the T5050's USB ID but works differently."** Several tablets, including Bosto pen displays, use the same ID, and the driver leaves them alone. If yours is a T5050 with newer firmware, [report it](https://github.com/Shuvam-Banerji-Seal/t5050-tablet/issues/new/choose). To try it anyway, set `allow_unknown_firmware = true` under `[device]` in the [settings file](settings.md).

**Pressure works on the "Try it" page but not in another app.** That app has to support tablets. Krita, GIMP and Inkscape do. Many websites don't.

**The cursor doesn't reach the edges of the screen, or gets there too early.** Choose "Line up the corners" under Area and touch the two printed marks it asks for.

**Lines follow behind the pen.** That is "Steady my hand" on the Pen page. Turn it down for a quicker response, everywhere or in one app: choose the app on the Buttons page first.

**Lines are too faint or too heavy.** Draw 10 to 20 normal strokes so the driver can learn how you press, or choose "Start over" under Pen, Learn how hard I press. You can also bend the pressure curve.

**The pen scrolls where you want to draw.** Add the app under Pen, Drawing apps. For a drawing website, add `title:` and part of the page's title.

**The pen draws or selects where you want to scroll.** Remove the app from that list. On desktops other than Hyprland the driver can't tell which app is in front, so choose "Everywhere" there, or give a button "Switch between drawing and scrolling".

**The pen only reaches part of the screen, or all screens at once.** A button set to "Switch between window and all monitors" was pressed. Press it again, or switch monitor to go back to normal.

**A button does nothing.** Watch the tablet's raw signals while you press it. If nothing appears, the tablet isn't sending anything.

```sh
t5050d --dump
```
