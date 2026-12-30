# Changelog

## 1.4.0 (2026-12-31)

### Better

- Holding the pen still right-clicks on time, even when the tablet sends nothing because the pen doesn't move.
- A steadied line catches up when the pen pauses, not only when it lifts.
- Double taps land on the same spot, even if the pen moves a little in between.
- After the computer wakes up, the tablet gets its start-up command again.
- A tablet is noticed as soon as it is plugged in, and the right one is chosen if another with the same ID is there too.
- Changes made to the settings file by hand apply by themselves.
- "Steady my hand" can differ in single apps.
- The driver keeps its share of the processor when the computer is busy.

### Fixed

- Two buttons set to the same mouse click no longer let go of each other's.
- A mouse button could stay down if the pen changed between drawing and scrolling while its upper button was held.
- Straight lines stop at the edge of the tablet instead of running past it.

## 1.3.0 (2026-12-31)

### Fixed

- Light touches draw. Input libraries ignore a pen until it is pressed to 5% of the scale, and the driver now accounts for that. Before, it could take a firm press to draw at all.
- Pressure is learned from your usual strokes instead of the hardest ones, which could leave normal strokes too faint to register.
- "Steady my hand" no longer slows down pointing and scrolling.

### New

- "Steady my hand" removes nearly all trembling at full strength, keeps the shape of small letters, and ends lines where you lift the pen.
- Buttons can do something else when held down, such as undo on a button that does another thing when pressed.
- Actions to slow the pen for detail and to draw straight lines, while a button is held.
- "Line up the corners" fits the tablet area to the printed marks with two touches.
- A Driver page: start at login, start again by itself, restart, repair access, copy a report, and save or load settings.
- Scroll speed for the dial, and how long to hold the pen still for a right click.
- Short messages on the screen when a button switches the dial or the pen. (Hyprland)

### Better

- If the driver ever stops or freezes, systemd starts it again.
- Talks to Hyprland directly, which is faster and can't hold up the pen.

## 1.2.0 (2026-12-29)

- A button can switch the tablet between covering just the focused window and covering all monitors. In window mode it follows the window you focus, move or resize. (Hyprland)
- The app is easier to find in app menus and has a listing for software centres.
- Guides for the settings file, troubleshooting and how the driver works.

## 1.1.0 (2026-12-29)

### New

- Tap and scroll: outside drawing apps, the pen works like a finger on a phone.
- A pressure curve you can bend yourself, with ready-made ones to start from.
- The dial switches between two sets of actions when pressed.
- Next monitor, as an action for any button.
- Shortcuts for single apps.
- A new look, drawn after the real tablet and pen.

### Better

- Pressure is learned from how you usually press. Before, one hard jab could leave every later stroke faint.
- "Steady my hand" smooths slow lines without making quick ones lag.
- The driver sends the tablet the same start-up command as the maker's own driver.
- The monitor setting survives logging out and in.

## 1.0.0 (2026-12-29)

First release: both pen buttons, pressure, the eight buttons and the dial, tablet area, and the settings app.
