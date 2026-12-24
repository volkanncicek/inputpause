# AGENTS.md

Coding agent guide for **InputPause**, a portable Windows app that pauses keyboard, mouse and touchpad input for a few minutes so the machine can be cleaned while it is on. The design is `docs/superpowers/specs/2026-12-18-inputpause-design.md`; open work is `BACKLOG.md`.

## Commands

- Run the main window: `cargo run`
- Before a commit: `cargo test`, `cargo clippy --all-targets`, `cargo fmt`
- Release build: `cargo build --release`, output `target/release/inputpause.exe`

`--lock <seconds>` runs the lock itself: it blacks out the screen and blocks input. Never start it, or a lock from the main window, without telling the user what will happen and getting their go.

To try out a lock that hangs, set `INPUTPAUSE_DEBUG_HANG` in a debug build: the lock process then stops reacting right after it starts, and has to be ended by its own last resort.

## How it is put together

One exe, two roles, chosen in `src/main.rs`: the eframe main window, and with `--lock` the lock process. The lock process must never start eframe: low-level hooks in an eframe process do not keep the Win key from opening Start (the design's spike findings have the measurement).

Every decision about when input comes back is plain Rust with unit tests. `unsafe` and Win32 calls belong only under `src/platform/windows/`.

## Critical rules

1. **Input always comes back.** Judge every change to the lock by its worst case: the user cannot type or click and has to reboot.
2. **Nothing outlives the process.** Never disable a device and never change a persistent system setting, because a crash would leave it changed.
3. **Never try to block Ctrl+Alt+Del, the power button or the lid switch.**
4. **No admin rights, driver or installer.** Double-clicking the exe is the whole setup.
5. **Windows only for now.** Other systems belong behind the platform module later; do not scatter per-OS branches.

## Working with the owner

The owner is learning Rust through this project: explain the Rust concepts a change introduces, using the code just written.
