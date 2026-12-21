<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/lockup/periphery-lockup-dark.png">
    <img src="assets/lockup/periphery-lockup-light.png" alt="Periphery" width="420">
  </picture>
</p>

<p align="center">The edges of your touchpad, put to work.</p>

<p align="center">
  <a href="https://github.com/DewashishCodes/periphery/releases/latest"><b>Download for Windows</b></a>
  ·
  <a href="#gestures">Gestures</a>
  ·
  <a href="#settings">Settings</a>
  ·
  <a href="#build-it">Build it</a>
</p>

Periphery is a small tray app for Windows laptops. Slide a finger along an edge
of the touchpad to change volume or brightness, or to move through windows and
tabs. Double-tap a corner to run an action of your choice.

The middle of the touchpad works as it always has. Only a touch that starts on
an edge or in a corner is treated as a gesture.

<p align="center">
  <img src="assets/demo/gestures.svg" alt="Animated diagram of the five gestures: slide the right edge for volume, the left edge for brightness, the bottom edge for windows, the top edge for tabs, and double-tap a corner to run an action" width="880">
</p>

## Gestures

| Where | Gesture | Result |
|---|---|---|
| Right edge | Slide up or down | Volume |
| Left edge | Slide up or down | Brightness of the built-in screen |
| Bottom edge | Slide sideways | Move through open windows, then lift to pick one |
| Top edge | Slide sideways | Move through tabs in the current app |
| Any corner | Double-tap | One action per corner |

While you slide volume or brightness, a small level bar shows at the side of
the screen and the pointer stays where it was. Hold Shift while you slide for
steps four times finer.

### Corner actions

Each corner can do one of these:

- **A built-in action:** open Terminal, take a screenshot, open Task View, mute,
  play or pause, show the desktop, lock the screen, or open the Claude desktop
  app.
- **A keyboard shortcut** that you type or record, such as `ctrl+shift+esc`.
- **Open something:** an app, a file, a folder or a web address. Type it, or
  click **Browse** to pick an app or file.

When you first run Periphery, the top left corner opens Terminal, the top right
takes a screenshot and the bottom right opens Task View. The bottom left does
nothing until you give it an action.

## Install

1. Download `periphery.exe` from the
   [latest release](https://github.com/DewashishCodes/periphery/releases/latest).
2. Put it in a folder where it can stay, such as `Documents\Periphery`.
3. Double-click it. The Periphery icon appears in the tray, next to the clock.
   If you cannot see it, click the small arrow there to show hidden icons.

There is no installer and nothing else to install. Periphery is one file of
about 4 MB.

Windows may show a blue "Windows protected your PC" box the first time, because
the file is not signed. Click **More info**, then **Run anyway**.

To run Periphery each time you sign in, open the settings and turn on
**Start with Windows**. Do this after you have put the file in its folder. If
you move the file later, turn the switch on again.

## What you need

- Windows 10 or 11, 64-bit.
- A laptop with a Precision Touchpad. Most laptops from the last few years have
  one. If Periphery cannot find one, it says so in the tray tooltip and at the
  top of the settings window.

## Settings

Click the tray icon to open the settings window. Right-click it for a short
menu where you can turn Periphery off and on, or quit.

<p align="center">
  <img src="assets/screenshots/settings.png" alt="The Periphery settings window, with a picture of the touchpad and a switch for each edge" width="380">
</p>

- **Edges:** switch each edge on or off, or swap volume and brightness.
- **Corners:** pick the action for each corner.
- **Edge width:** how much of the touchpad counts as an edge.
- **Slide speed:** how far you slide to cover the full range.
- **Hold pointer still:** keep the pointer in place while you slide.
- **Fine control:** hold Shift while sliding for steps four times finer.
- **Precise sliding:** use the finer steps all the time.
- **Start with Windows:** run Periphery when you sign in.

Changes take effect at once. Settings are saved in
`%APPDATA%\Periphery\config.txt`.

## Good to know

- Brightness works on the built-in screen only, not on external monitors.
- Volume follows the current output device, so it works with headphones too.
- A touch with two or more fingers is never a gesture, so scrolling and
  pinching work as before.
- The window gesture holds Alt and presses Tab. The tab gesture holds Ctrl and
  presses Tab, so it works in browsers, editors and other apps that use that
  shortcut.
- A recorded shortcut cannot include the Windows key. Type it instead, such as
  `win+e`.
- Open Terminal starts Windows Terminal, or Command Prompt if Windows Terminal
  is not installed.
- Periphery makes no network connections and collects nothing.

## Remove it

1. Open the settings and turn off **Start with Windows**.
2. Right-click the tray icon and choose **Quit**.
3. Delete `periphery.exe` and the folder `%APPDATA%\Periphery`.

## Build it

Periphery is written in Rust and builds with the GNU toolchain.

1. Install [Rust](https://rustup.rs). The right toolchain is picked up from
   `rust-toolchain.toml`.
2. Install a MinGW-w64 build such as [WinLibs](https://winlibs.com) into a
   folder without spaces in its path. This repo expects `C:\winlibs`. If yours
   is elsewhere, change the two paths in `.cargo/config.toml` and set the
   `WINDRES` variable to your `windres.exe`.
3. Build and run:

```
cargo build --release
.\target\release\periphery.exe
```

Run the tests with `cargo test --release`.

To see how each touch was understood, start it with `--debug` and send stderr
to a file:

```
.\target\release\periphery.exe --debug 2> touches.log
```

## How it works

- Touch positions come from Raw Input, read as HID reports from the touchpad.
- Volume is set through Core Audio and brightness through the display driver,
  so the full 0 to 100 range is exact.
- A low-level mouse hook holds the pointer still and catches corner taps. It
  is installed only while a gesture is in progress, so normal pointer use
  never passes through the app.
- The settings window is the same exe started with `--settings`, built with
  egui. It runs only while open, so the tray app stays small.

## Credits

Periphery was inspired by [Brink](https://zerowing.in/brink/) for macOS. It is
written from scratch for Windows and shares no code with it.

The icons and wordmark are in `assets/`. See
[assets/README.md](assets/README.md) for which file is used where.

## Licence

MIT. See [LICENSE](LICENSE).
