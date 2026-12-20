<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/lockup/periphery-lockup-dark.png">
    <img src="assets/lockup/periphery-lockup-light.png" alt="Periphery" width="420">
  </picture>
</p>

<p align="center">The edges of your touchpad, put to work.</p>

Periphery is a small Windows tray app. Slide a finger along an edge of the
touchpad to change volume or brightness, or to move through windows and tabs.
Double-tap a corner to run an action of your choice.

It was inspired by [Brink](https://zerowing.in/brink/) for macOS and is written
from scratch for Windows.

## What it does

| Where | Gesture | Result |
|---|---|---|
| Right edge | Slide up or down | Volume |
| Left edge | Slide up or down | Brightness of the built-in screen |
| Bottom edge | Slide sideways | Move through open windows |
| Top edge | Slide sideways | Move through tabs in the current app |
| Any corner | Double-tap | One action per corner |

A corner can run a built-in action (terminal, screenshot, Task View, mute,
play or pause, show desktop, lock), press a keyboard shortcut you pick, or open
an app, file or web address.

While you slide volume or brightness, a small level bar shows at the side of
the screen and the pointer stays where it was.

## Settings

Click the tray icon to open the settings window. Right-click it for a short
menu with an on and off switch.

- **Edges:** switch each edge on or off, or swap volume and brightness.
- **Corners:** pick the action for each corner.
- **Feel:** edge width, slide speed, and whether the pointer holds still.
- **Fine control:** hold Shift while sliding for steps four times finer.
- **Start with Windows:** run Periphery when you sign in.

Settings are saved in `%APPDATA%\Periphery\config.txt`.

## What you need

- Windows 10 or 11.
- A laptop with a Precision Touchpad. Most laptops from the last few years
  have one. Periphery tells you in its tray tooltip if it cannot find one.

Brightness works on the built-in screen only, not on external monitors.

## Build it

Periphery is written in Rust and builds with the GNU toolchain.

1. Install [Rust](https://rustup.rs). The right toolchain is picked up from
   `rust-toolchain.toml`.
2. Install a MinGW-w64 build such as [WinLibs](https://winlibs.com) into a
   folder without spaces in its path. This repo expects `C:\winlibs`; change
   `.cargo/config.toml` and the `WINDRES` variable if yours is elsewhere.
3. Build and run:

```
cargo build --release
target/release/periphery.exe
```

Run the tests with `cargo test --release`.

Start it with `--debug` and send stderr to a file to log how each touch was
understood.

## How it works

- Touch positions come from Raw Input, read as HID reports from the touchpad.
- Volume is set through Core Audio and brightness through the display driver,
  so the full 0 to 100 range is exact.
- A low-level mouse hook holds the pointer still and catches corner taps. It
  is installed only while a gesture is in progress, so normal pointer use
  never passes through the app.
- The settings window is the same exe started with `--settings`, built with
  egui. It runs only while open, so the tray app stays small.

## Logo

The icons and wordmark are in `assets/`. See `assets/README.md` for which file
is used where.

## Licence

MIT. See [LICENSE](LICENSE).
