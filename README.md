# InputPause

Pause your keyboard, mouse and touchpad for a few minutes, so you can wipe your computer clean while it is on.

![The InputPause window, one big key that says 2 minutes, next to the black screen it shows during a pause](assets/screenshot.png)

Pick 1 to 10 minutes and press the big key. After a three-second countdown the screen turns black, which also makes dust and smudges easy to see, and nothing you press or touch does anything until the time is up.

## Install

Download `InputPause.exe` from the [latest release](https://github.com/volkanncicek/inputpause/releases/latest) and double-click it. There is nothing to install, and it needs no administrator rights. Windows 10 and 11, 64-bit.

The exe is not signed yet, so Windows may show a SmartScreen warning. You can check that the file was built from this repository with the [GitHub CLI](https://cli.github.com): `gh attestation verify InputPause.exe --repo volkanncicek/inputpause`

## Resume early

Any of these ends the pause before the time is up:

- Hold the key on the black screen for 3 seconds with the mouse or touchpad.
- Hold Ctrl+Shift+U for 2 seconds. To use other keys, open Settings, click the keys shown there and press the new ones.
- Press Ctrl+Alt+Del.

A cloth moving over the keyboard or touchpad does neither of the first two: letting go, sliding off the key or pressing any other key starts the count over.

## Your input always comes back

- The pause never lasts longer than the time you picked, 10 minutes at most.
- InputPause changes no Windows settings and disables no devices. If it crashes or you end it, Windows gives your input back at once.
- If the pause ever hangs, it ends itself 10 seconds after its time, and the main window ends it if even that fails.

## What it cannot block

- Keys the laptop handles itself, on many models brightness, airplane mode and keyboard backlight. Windows never sees them.
- Win+L. Windows locks your session, and that ends the pause.
- The power button and closing the lid.
- Input into windows that run as administrator, if one comes to the front during the pause.
- Three- and four-finger touchpad gestures on Windows versions that do not let an app take them over.
- Swiping in from the edge of a touch screen. Touch screens are untested so far; [tell us](https://github.com/volkanncicek/inputpause/issues) how it goes on yours.

## Build it yourself

With [Rust](https://rustup.rs) installed, run `cargo build --release`. The result is `target/release/inputpause.exe`.

## License

[MIT](LICENSE). The bundled font is a subset of [Archivo](https://github.com/Omnibus-Type/Archivo), under the [SIL Open Font License](assets/fonts/OFL.txt).
