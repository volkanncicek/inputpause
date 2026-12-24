# InputPause v0.1.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build InputPause, a portable Windows exe that pauses keyboard, mouse, touchpad and touch input for a chosen time so the machine can be cleaned, and that always gives input back.

**Architecture:** One exe with two roles. Without arguments it is the eframe main window; with `--lock` it is the lock process, pure Win32 and never touching eframe, because hooks in an eframe process do not block the Win key (see the spec's spike findings). The main window starts the lock process and is its watchdog. A plain-Rust core (`session`, `unlock`, `keys`, `combo`, `config`, `i18n`) holds every decision about when input returns and is unit-tested without Win32; `platform/windows` is the only `unsafe` module.

**Tech Stack:** Rust stable (the installed toolchain), `eframe`/`egui`, `windows` crate, `serde` + `toml`, `sys-locale`. Add every crate with `cargo add` so `Cargo.toml` gets the current version; never type a version number by hand.

**Spec:** `docs/superpowers/specs/2026-12-18-inputpause-design.md`

**The owner is learning Rust through this build.** Whoever implements a task explains, in the conversation, the Rust concepts that task introduces (ownership, borrowing, enums and `match`, traits, `Result`, closures, `unsafe` and FFI) with reference to the code just written. That explanation is part of the task, not an extra.

## Global Constraints

- Windows 10 and 11, x64; one portable `InputPause.exe`; no installer, no admin rights, no driver.
- Durations: presets of 1, 2 and 5 minutes; custom whole minutes from 1 to 10.
- Pre-lock countdown: 3 seconds, cancellable with a button or Esc; input is not blocked during it.
- Ring unlock: left button held 3 seconds with the cursor inside the ring; touch- or pen-synthesised clicks never count.
- Combo unlock: default `Ctrl+Shift+U`; at least one modifier and exactly one non-modifier; held 2 seconds with no other key down.
- Never disable a device, never change a persistent system setting, never try to block Ctrl+Alt+Del.
- `unsafe` lives only under `src/platform/windows/`.
- Every file the repo holds is English; UI strings exist in English and Turkish.
- `Cargo.lock` is committed.

## Review Focus

1. **A corrupt, unreadable or unwritable settings file.** The app must start with defaults and keep running; saving falls back from beside-the-exe to `%APPDATA%\InputPause`. Test in Task 2.
2. **Keys already held when the lock starts** (the user still holding a modifier). Their key-ups must pass through, or other apps see a stuck key. Test in Task 4 (`KeyTracker`).
3. **The machine sleeps or the session locks (Win+L) during a lock.** After resume, a deadline that has passed must end the lock on the next tick, not wait out the remaining time again. Test in Task 3.
4. **A custom duration that is 0, above 10, or not a number.** The main window refuses it and keeps Pause disabled; config parsing clamps a stored value into range. Tests in Task 2; manual check in Task 8.
5. **A monitor plugged in or removed during a lock.** Overlays are rebuilt on `WM_DISPLAYCHANGE` so every monitor stays covered. Manual check in Task 6.

---

### Task 0: Spike (done 2026-12-23)

Findings are in the spec under "Spike findings"; the code was throwaway and is deleted.

### Task 1: Crate skeleton and command line

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/cli.rs`
- Modify: `AGENTS.md` (rewrite for the Rust app: run, test, build, layout, the critical rules kept from the old file)

**Interfaces:**
- Produces: `enum Mode { App, Lock(LockArgs) }`, `struct LockArgs { seconds: u64, combo: Combo, language: Language }` (Task 2's types) and `fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Mode, String>` in `src/cli.rs`. The lock form is `--lock <seconds> --combo <combo> --language <en|tr>`; combo defaults to `Ctrl+Shift+U` and language to `en`.

- [x] **Step 1: `cargo init --vcs none --name inputpause`, then `cargo add eframe`. Later tasks add each crate, and each `windows` feature, when they first use it. Release profile: `lto = true`, `codegen-units = 1`, `strip = true`, `opt-level = "z"`; `#![windows_subsystem = "windows"]` in `main.rs`.**

- [x] **Step 2: Write failing tests in `src/cli.rs`:** `no_args_is_app` (`parse_args(["inputpause"])` → `Mode::App`), `lock_with_all_args` (`["x","--lock","120","--combo","Ctrl+Alt+P","--language","tr"]`), `lock_uses_defaults` (`["x","--lock","60"]`), `lock_missing_seconds_is_error`, `lock_seconds_out_of_range_is_error` (`0` and `601`), `lock_options_without_lock_are_error`, `unknown_language_is_error`, `unknown_flag_is_error`.

- [x] **Step 3: Run `cargo test cli` → FAIL. Implement `parse_args`. Run again → PASS.**

- [x] **Step 4: `main.rs` dispatches on `Mode` (the lock branch is a `todo!()` until Task 5; the app branch opens an empty eframe window titled "InputPause"). `cargo run` shows the window.**

- [x] **Step 5: Rewrite `AGENTS.md`; commit `Cargo.toml Cargo.lock src AGENTS.md` as "Add the Rust crate skeleton and command-line parsing".**

### Task 2: Settings and unlock combo (done)

**Files:** `src/config.rs`, `src/combo.rs`, `src/i18n.rs` (only `Language` for now; Task 6 adds the strings)

**Interfaces:**
- Produces in `combo.rs`: `struct Combo { modifiers: Modifiers, key: u16 }` (virtual-key code), `struct Modifiers { ctrl, shift, alt, win: bool }`, `"ctrl+shift+u".parse::<Combo>() -> Result<Combo, ComboError>`, `Display` (prints `Ctrl+Shift+U`), `Default` (`Ctrl+Shift+U`).
- Produces in `config.rs`: `struct Settings { duration_minutes: u8, combo: Combo, language: Option<Language> }` with `Default` (2 minutes, default combo, `None` = follow system), `fn load() -> Settings` (never fails), `fn save(&Settings) -> io::Result<()>`. The file is beside the exe, or in `%APPDATA%\InputPause` when that folder is not writable; the newer file is read.
- Produces in `i18n.rs`: `enum Language { English, Turkish }` with `from_code` and `code`.

### Task 3: Lock session state machine

**Files:**
- Create: `src/session.rs`

**Interfaces:**
- Produces: `enum Phase { Locked { deadline: Instant }, Releasing { since: Instant }, Done }`, `struct Session` with `fn start(duration: Duration, now: Instant) -> Self` (enters `Locked`), `fn phase(&self) -> Phase`, `fn unlock(&mut self, now: Instant)` (`Locked` → `Releasing`), `fn tick(&mut self, now: Instant, all_keys_released: bool)` (`Locked` past its deadline → `Releasing`; `Releasing` → `Done` once all keys are released or 5 seconds have passed), `fn remaining(&self, now: Instant) -> Duration`. Time is always passed in, never read inside, so tests are deterministic. The 3-second pre-lock countdown belongs to the main window (Task 8), before the lock process exists.

- [x] **Step 1: Failing tests:** `starts_locked_with_deadline`, `tick_before_deadline_stays_locked`, `tick_at_deadline_releases`, `tick_long_after_deadline_releases_at_once` (now = deadline + 1 hour, the sleep/resume case), `unlock_releases_early`, `unlock_while_releasing_keeps_original_since`, `unlock_when_done_stays_done`, `releasing_waits_for_keys`, `releasing_gives_up_after_5s`, `remaining_counts_down_to_zero`.

- [x] **Step 2: Run `cargo test session` → FAIL; implement; run → PASS.**

- [x] **Step 3: Commit `src/session.rs src/main.rs` as "Add the lock session state machine".**

### Task 4: Unlock detectors and key tracking (done)

**Files:** `src/unlock.rs`, `src/keys.rs`, `src/combo.rs`

**Interfaces:**
- Produces in `combo.rs`: `fn Combo::held_alone(&self, held: &HashSet<u16>) -> bool`.
- Produces in `unlock.rs`: `struct RingHold` (`Default`) with `fn pointer(&mut self, event: PointerEvent, now: Instant)`, `fn progress(&self, now: Instant) -> f32` and `fn complete(&self, now: Instant) -> bool`; `enum PointerEvent { Down { inside: bool, synthesized: bool }, Move { inside: bool }, Up }`; `struct ComboHold` with `fn new(combo: Combo) -> Self`, `fn keys(&mut self, held: &HashSet<u16>, now: Instant)` and `fn complete(&self, now: Instant) -> bool`.
- Produces in `keys.rs`: `struct KeyTracker` with `fn new(already_held: HashSet<u16>) -> Self` (starts swallowing at once), `down(vk) -> Verdict`, `up(vk) -> Verdict`, `held()`, `stop_swallowing()`, `all_swallowed_released()` and `forget_keys()`; `enum Verdict { Swallow, Pass }`.

### Task 5: Lock process and low-level hooks

**Files:**
- Create: `src/platform/mod.rs`, `src/platform/windows/mod.rs`, `src/platform/windows/hooks.rs`, `src/platform/windows/gestures.rs`, `src/platform/windows/lock.rs`
- Modify: `src/main.rs` (replace the Task 1 `todo!()`)

**Interfaces:**
- Consumes: `LockArgs` (Task 1), `Session` (Task 3), `KeyTracker`, `Verdict`, `RingHold`, `ComboHold`, `PointerEvent` (Task 4).
- Produces in `hooks.rs`: `struct Hooks` with `fn install(already_held: HashSet<u16>, sink: std::sync::mpsc::Sender<InputEvent>) -> windows::core::Result<Hooks>` (blocks from the moment it returns), `fn release(&self)` (calls `KeyTracker::stop_swallowing` and stops blocking the mouse), `fn all_swallowed_released(&self) -> bool`, `fn unreleased(&self) -> Vec<u16>` for the message when a key never came up, and `Drop` that ends the hook thread and unhooks. `enum InputEvent { Key { held: HashSet<u16> }, Pointer(PointerEvent) }`: the hook knows the ring rectangles, so it computes `inside` and `synthesized` itself.
- Produces in `gestures.rs`: `struct GestureBlock` with `fn start() -> Option<GestureBlock>` (`None` when `TouchpadGesturesController::IsSupported()` is false or registration fails; the lock then runs without it) and `Drop` that disables the controller. It declares all six `TouchpadGlobalGestureKinds` and handles no events. Create it on the lock's message-loop thread, which the controller requires, after the overlay is in the foreground, because Windows ignores controllers of background processes.
- Produces in `lock.rs`: `fn run(args: LockArgs) -> windows::core::Result<()>`, the whole life of the lock process: collect held keys with `GetAsyncKeyState`, install the hooks, then loop on this thread's messages with a 50 ms timer, draining `InputEvent`s into `RingHold` and `ComboHold` and calling `Session::tick`, until `Phase::Done`. The clock decides when the lock ends, never the arrival of a `WM_TIMER`, because other code on the thread can post one.

Key-ups on the Ctrl+Alt+Del screen never reach the hook, so `KeyTracker::forget_keys` runs when the desktop switches back (`SetWinEventHook` with `EVENT_SYSTEM_DESKTOPSWITCH`). `GetAsyncKeyState` collects the already-held keys by their left and right modifier codes, never the generic `VK_SHIFT`, `VK_CONTROL` and `VK_MENU`, which the hook does not report.

Both hooks are installed on a dedicated thread that only runs a `GetMessageW` loop. The callbacks do no I/O: they update the tracker, send an `InputEvent` and return, because a late answer makes Windows pass the event on and eventually drop the hook. Mouse buttons and wheel are swallowed everywhere, the ring included (the ring works from the events the hook reports); moves pass. Synthesised = `dwExtraInfo & 0xFFFFFF00 == 0xFF515700`.

- [x] **Step 1: Implement (the logic it calls is tested in Tasks 3 and 4).**

- [ ] **Step 2: On the owner's go, run `inputpause --lock 10` and check with them:** typing, Win, Alt+Tab, media keys and clicks do nothing, the cursor moves, three- and four-finger touchpad swipes and taps do nothing (this is the first real test of `gestures.rs`; it needs a foreground window, so Task 5 shows one plain black overlay window until Task 6 replaces it), Ctrl+Alt+Del works, holding Ctrl+Shift+U for 2 seconds ends it early, everything returns after 10 seconds, the combo still works after opening and cancelling the Ctrl+Alt+Del screen, and no modifier is stuck afterwards, including one held while the lock started.

- [x] **Step 3: Commit `src/platform src/main.rs Cargo.toml Cargo.lock` as "Add the lock process with keyboard and mouse hooks".**

- [x] **Step 4: Independent review of this task's diff by a fresh subagent; fix what it confirms before Task 6.** Still to check on a real screen: Win+L ends the lock and the user can sign back in, `taskkill /IM inputpause.exe` ends the whole lock, and a modifier held while the lock starts is not stuck afterwards.

### Task 6: Overlay windows and display-awake

**Files:**
- Create: `src/platform/windows/overlay.rs`, `src/platform/windows/power.rs`
- Modify: `src/i18n.rs` (Task 2 created the `Language` enum)

**Interfaces:**
- Adds to `Hooks`: `fn set_ring_rects(&self, rects: Vec<RECT>)`; the hook state already holds the list.
- Produces: `struct Overlays` with `fn show(text: &OverlayText) -> windows::core::Result<Overlays>`, `fn update(&self, remaining: Duration, ring_progress: f32)`, `fn rebuild(&mut self)` (on `WM_DISPLAYCHANGE`), `Drop` closes all windows. `struct OverlayText { remaining_label: String, hint: String }`. `fn keep_display_awake(on: bool)` in `power.rs` (`SetThreadExecutionState` with `ES_CONTINUOUS | ES_DISPLAY_REQUIRED`, and `ES_CONTINUOUS` alone to clear).
- Produces in `i18n.rs`: `fn system_language() -> Language` (`sys-locale`; any `tr*` locale → Turkish, everything else English), `fn text(lang: Language, key: Key) -> &'static str` for every UI string.

One borderless `WS_EX_TOPMOST | WS_EX_TOOLWINDOW` popup per monitor from `EnumDisplayMonitors`, black background, GDI drawing: remaining time large in the centre, the ring below it with a progress arc, the hint text under the ring (English and Turkish copy: "Hold the ring for 3 seconds, or hold {combo} for 2 seconds, to resume early." / "Erken devam etmek için halkayı 3 saniye ya da {combo} tuşlarını 2 saniye basılı tut."). The ring and hint use a bright colour so they read at low brightness. Windows are brought to the foreground with `SetForegroundWindow` when shown.

- [ ] **Step 1: Failing tests in `i18n.rs`:** `tr_locales_are_turkish` (`"tr-TR"`, `"tr"`), `others_are_english` (`"en-US"`, `"de-DE"`, `""`), `every_key_has_both_languages`. Implement; run `cargo test i18n` → PASS.**

- [ ] **Step 2: Implement `Overlays` and `power.rs`.**

- [ ] **Step 3: Show the overlays from `lock::run`, then on the owner's go run `inputpause --lock 20` and check:** every monitor black including the taskbar, time and ring visible, holding the ring for 3 seconds ends it early, plugging or unplugging a monitor keeps every screen covered, the display does not dim with a short screen timeout.

- [ ] **Step 4: Commit `src/platform src/i18n.rs src/main.rs Cargo.toml Cargo.lock` as "Add per-monitor overlays, display-awake and UI strings".**

- [ ] **Step 5: Independent review of this task's diff by a fresh subagent; fix what it confirms before Task 7.**

### Task 7: Starting and watching the lock process

**Files:**
- Create: `src/lock_client.rs`

**Interfaces:**
- Consumes: the `--lock` command line (Task 1).
- Produces: `struct LockClient` with `fn start(duration: Duration, combo: &Combo, language: Language) -> std::io::Result<LockClient>` and `fn poll(&mut self, now: Instant) -> Option<LockEnd>`; `enum LockEnd { Finished, Failed, Killed }`. It is the watchdog: `poll` kills the child when it is still alive 10 seconds after the lock duration (5 for the releasing phase, 5 of margin). `std::process::Child` is enough, so this file needs no `unsafe`. The kill decision is a plain function `fn overdue(started: Instant, duration: Duration, now: Instant) -> bool`.

- [ ] **Step 1: Failing tests:** `not_overdue_at_deadline`, `not_overdue_while_releasing` (deadline + 5 s), `overdue_after_margin` (deadline + 11 s). Implement; run → PASS.

- [ ] **Step 2: Add a debug-build-only `--debug-hang` flag that makes the lock process stop pumping messages right after locking. The end-to-end kill is checked in Task 8, once the main window can start a lock.**

- [ ] **Step 3: Commit `src/lock_client.rs src/cli.rs src/platform src/main.rs` as "Start the lock process and kill it when it overruns".**

- [ ] **Step 4: Independent review of this task's diff by a fresh subagent; fix what it confirms before Task 8.**

### Task 8: Main window and wiring

**Files:**
- Create: `src/app/mod.rs`, `src/app/settings_view.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: everything above. Remove the `#[allow(dead_code)]` on `mod config` in `main.rs`.

Main window per the spec's sketch: title, one-line description, 1 / 2 / 5 minute buttons, a custom minutes field (accepts whole numbers 1 to 10 only; Pause is disabled while it holds anything else), "Pause input" button, Settings. Pressing Pause: the window shows "Locking in 3..." with Cancel (Esc too); when the countdown ends, `LockClient::start`. While a lock runs the window stays open behind the overlays, repaints every 250 ms and calls `LockClient::poll`; hiding it is unnecessary and risks eframe no longer repainting, which would stop the watchdog. On `Finished` it returns to normal; on `Failed` or `Killed` it says so in one line. Closing the window during a lock is not possible, since input is blocked. Settings view: combo field (validated with `Combo::parse`, error shown inline), language (System / English / Türkçe), Save calls `config::save` and shows an error if both paths fail.

- [ ] **Step 1: Implement.**

- [ ] **Step 2: Run the spec's manual checklist with the owner, on their go, at a 1-minute lock:** non-admin and admin account; an elevated window focused when locking; two monitors; touch screen; touchpad gestures; Alt+Tab, Win, media keys; Ctrl+Alt+Del; ring unlock; combo unlock; a cloth-like press of several keys including the combo does not unlock; ending the process from Task Manager returns input; the watchdog path; custom minutes 0, 11 and "abc" keep Pause disabled. Record any failure as a fix before moving on.

- [ ] **Step 3: Commit `src/app src/main.rs` as "Add the main window and wire the lock flow".**

### Task 9: README and release build

**Files:**
- Create: `README.md`
- `assets/icon.png` and `assets/icon.ico` are drawn for this app (done)

- [ ] **Step 1: Write `README.md`: what it is ("pause your keyboard, mouse and touch input while you clean your computer"), download and run, how to resume early, the Known limits list from the spec, how it keeps input safe (the six paths, briefly), build from source (`cargo build --release`), licence. The exe size comes from the release build, not from memory.**

- [ ] **Step 2: `cargo build --release`; run the release exe once through a 1-minute lock with the owner.**

- [ ] **Step 3: Commit as "Add the README and exe icon". Creating the GitHub repo, the tag workflow with attestation and the `v0.1.0` tag follow the `repo-standard` item in `BACKLOG.md`.**

### Task 10: Code pass before the release

- [x] **Step 1: With everything working and tested, read the whole code once as one piece: names, module boundaries, duplicated logic, comments that no longer hold, idioms the current Rust edition does better. Change only what reads better; behaviour stays, and the tests prove it.**

- [x] **Step 2: Independent review of the whole branch by a fresh subagent; fix what it confirms.**
