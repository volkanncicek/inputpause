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
- Produces: `enum Mode { App, Lock(LockArgs) }`, `struct LockArgs { seconds: u64, combo: String, language: String }` and `fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Mode, String>` in `src/cli.rs`. The lock form is `--lock <seconds> --combo <combo> --language <en|tr>`; combo defaults to `Ctrl+Shift+U` and language to `en`.

- [x] **Step 1: `cargo init --vcs none --name inputpause`, then `cargo add eframe`. Later tasks add each crate, and each `windows` feature, when they first use it. Release profile: `lto = true`, `codegen-units = 1`, `strip = true`, `opt-level = "z"`; `#![windows_subsystem = "windows"]` in `main.rs`.**

- [x] **Step 2: Write failing tests in `src/cli.rs`:** `no_args_is_app` (`parse_args(["inputpause"])` → `Mode::App`), `lock_with_all_args` (`["x","--lock","120","--combo","Ctrl+Alt+P","--language","tr"]`), `lock_uses_defaults` (`["x","--lock","60"]`), `lock_missing_seconds_is_error`, `lock_seconds_out_of_range_is_error` (`0` and `601`), `lock_options_without_lock_are_error`, `unknown_language_is_error`, `unknown_flag_is_error`.

- [x] **Step 3: Run `cargo test cli` → FAIL. Implement `parse_args`. Run again → PASS.**

- [x] **Step 4: `main.rs` dispatches on `Mode` (the lock branch is a `todo!()` until Task 5; the app branch opens an empty eframe window titled "InputPause"). `cargo run` shows the window.**

- [x] **Step 5: Rewrite `AGENTS.md`; commit `Cargo.toml Cargo.lock src AGENTS.md` as "Add the Rust crate skeleton and command-line parsing".**

### Task 2: Settings and unlock combo

**Files:**
- Create: `src/config.rs`, `src/combo.rs`, `src/i18n.rs` (only `#[derive(Serialize, Deserialize)] enum Language { English, Turkish }` for now; Task 6 adds the strings)

**Interfaces:**
- Produces: `struct Combo { modifiers: Modifiers, key: u16 }` (virtual-key code), `struct Modifiers { ctrl: bool, shift: bool, alt: bool, win: bool }`, `fn Combo::parse(s: &str) -> Result<Combo, ComboError>`, `impl Display for Combo` (prints `Ctrl+Shift+U`), `fn Combo::modifier_vks(&self) -> Vec<u16>` (both left and right codes per modifier).
- Produces: `struct Settings { duration_minutes: u8, combo: Combo, language: Option<Language> }` with `Default` (2 minutes, `Ctrl+Shift+U`, `None` = follow system), `fn load() -> Settings` (never fails: any read or parse error yields `Default`), `fn save(&Settings) -> std::io::Result<()>`, `fn config_paths() -> [PathBuf; 2]` (beside the exe, then `%APPDATA%\InputPause\inputpause.toml`).

- [ ] **Step 1: Failing tests in `combo.rs`:** `parses_default` (`"ctrl+shift+u"` → ctrl, shift, key `0x55`), `case_and_spaces_ignored` (`" Ctrl + Shift + U "`), `rejects_no_modifier` (`"u"`), `rejects_only_modifiers` (`"ctrl+shift"`), `rejects_two_keys` (`"ctrl+a+b"`), `rejects_unknown_name` (`"ctrl+foo"`), `display_roundtrip` (`Combo::parse(&c.to_string()) == Ok(c)`). Supported key names: `a`–`z`, `0`–`9`, `f1`–`f12`, `space`, `enter`, `esc`, `backspace`, `tab`.

- [ ] **Step 2: Failing tests in `config.rs`** using a temp dir passed to an inner `load_from(&Path)` / `save_to(&Path)`: `missing_file_gives_default`, `garbage_file_gives_default` (`"not = [toml"`), `bad_combo_gives_default_combo_keeps_rest`, `duration_clamped` (stored `0` → `1`, stored `99` → `10`), `save_then_load_roundtrip`. `save` tries the first path of `config_paths()` and falls back to the second when the write fails.

- [ ] **Step 3: Run `cargo test` → FAIL; implement; run → PASS.**

- [ ] **Step 4: Commit `src/combo.rs src/config.rs src/i18n.rs src/main.rs Cargo.toml Cargo.lock` as "Add settings storage and unlock-combo parsing".**

### Task 3: Lock session state machine

**Files:**
- Create: `src/session.rs`

**Interfaces:**
- Produces: `enum Phase { Locked { deadline: Instant }, Releasing { since: Instant }, Done }`, `struct Session` with `fn start(duration: Duration, now: Instant) -> Self` (enters `Locked`), `fn phase(&self) -> &Phase`, `fn unlock(&mut self, now: Instant)` (`Locked` → `Releasing`), `fn tick(&mut self, now: Instant, all_keys_released: bool)` (`Locked` past its deadline → `Releasing`; `Releasing` → `Done` once all keys are released or 5 seconds have passed), `fn remaining(&self, now: Instant) -> Duration`. Time is always passed in, never read inside, so tests are deterministic. The 3-second pre-lock countdown belongs to the main window (Task 8), before the lock process exists.

- [ ] **Step 1: Failing tests:** `starts_locked_with_deadline`, `tick_before_deadline_stays_locked`, `tick_past_deadline_releases`, `tick_long_after_deadline_releases_at_once` (now = deadline + 1 hour, the sleep/resume case), `unlock_releases_early`, `unlock_while_releasing_keeps_original_since`, `releasing_waits_for_keys`, `releasing_gives_up_after_5s`, `remaining_counts_down_to_zero`.

- [ ] **Step 2: Run `cargo test session` → FAIL; implement; run → PASS.**

- [ ] **Step 3: Commit `src/session.rs src/main.rs` as "Add the lock session state machine".**

### Task 4: Unlock detectors and key tracking

**Files:**
- Create: `src/unlock.rs`, `src/keys.rs`

**Interfaces:**
- Consumes: `Combo`, `Combo::modifier_vks` (Task 2).
- Produces in `unlock.rs`: `struct RingHold` with `fn pointer(&mut self, ev: PointerEvent, now: Instant)` and `fn complete(&self, now: Instant) -> bool` (3 s); `enum PointerEvent { Down { inside: bool, synthesized: bool }, Up, Move { inside: bool } }`. `struct ComboHold` with `fn new(combo: Combo) -> Self`, `fn key(&mut self, held: &HashSet<u16>, now: Instant)` and `fn complete(&self, now: Instant) -> bool` (2 s).
- Produces in `keys.rs`: `struct KeyTracker` with `fn new(already_held: HashSet<u16>) -> Self` (starts swallowing at once), `fn down(&mut self, vk: u16) -> Verdict`, `fn up(&mut self, vk: u16) -> Verdict`, `fn held(&self) -> &HashSet<u16>`, `fn stop_swallowing(&mut self)`, `fn all_swallowed_released(&self) -> bool`; `enum Verdict { Swallow, Pass }`. While swallowing, every key-down is swallowed; a key that was not already held is remembered, and a key-up is swallowed only for remembered keys. An already-held key auto-repeats, so its repeats must not make it remembered: its key-up has to reach the other apps, which saw its key-down. After `stop_swallowing`, remembered keys' key-ups are still swallowed until released.

- [ ] **Step 1: Failing tests in `unlock.rs`:** `ring_hold_3s_completes`, `ring_released_early_resets`, `ring_leaving_cancels`, `ring_down_outside_never_starts`, `ring_synthesized_touch_ignored`, `combo_hold_2s_completes`, `combo_with_extra_key_never_completes` (combo + `0x41` held), `combo_partial_never_completes`, `combo_release_resets_timer`, `combo_left_or_right_modifier_counts` (`0xA2` left Ctrl and `0xA3` right Ctrl both satisfy ctrl).

- [ ] **Step 2: Failing tests in `keys.rs`:** `swallowed_down_swallows_its_up`, `key_held_before_lock_passes_its_up`, `repeat_of_held_key_is_swallowed_but_its_up_passes`, `after_stop_remembered_ups_still_swallowed`, `after_stop_new_keys_pass`, `all_swallowed_released_tracks_state`, `held_reflects_physical_state`.

- [ ] **Step 3: Run `cargo test unlock keys` → FAIL; implement; run → PASS.**

- [ ] **Step 4: Commit `src/unlock.rs src/keys.rs src/main.rs` as "Add hold-to-unlock detectors and key tracking".**

### Task 5: Lock process and low-level hooks

**Files:**
- Create: `src/platform/mod.rs`, `src/platform/windows/mod.rs`, `src/platform/windows/hooks.rs`, `src/platform/windows/gestures.rs`, `src/platform/windows/lock.rs`
- Modify: `src/main.rs` (replace the Task 1 `todo!()`)

**Interfaces:**
- Consumes: `LockArgs` (Task 1), `Session` (Task 3), `KeyTracker`, `Verdict`, `RingHold`, `ComboHold`, `PointerEvent` (Task 4).
- Produces in `hooks.rs`: `struct Hooks` with `fn install(already_held: HashSet<u16>, sink: std::sync::mpsc::Sender<InputEvent>) -> windows::core::Result<Hooks>` (blocks from the moment it returns), `fn release(&self)` (calls `KeyTracker::stop_swallowing` and stops blocking the mouse), `fn all_swallowed_released(&self) -> bool`, `fn set_ring_rects(&self, rects: Vec<RECT>)`, and `Drop` that ends the hook thread and unhooks. `enum InputEvent { Key { held: HashSet<u16> }, Pointer(PointerEvent) }`: the hook knows the ring rectangles, so it computes `inside` and `synthesized` itself.
- Produces in `gestures.rs`: `struct GestureBlock` with `fn start() -> Option<GestureBlock>` (`None` when `TouchpadGesturesController::IsSupported()` is false or registration fails; the lock then runs without it) and `Drop` that disables the controller. It declares all six `TouchpadGlobalGestureKinds` and handles no events. Create it on the lock's message-loop thread, which the controller requires, after the overlay is in the foreground, because Windows ignores controllers of background processes.
- Produces in `lock.rs`: `fn run(args: LockArgs) -> windows::core::Result<()>`, the whole life of the lock process: collect held keys with `GetAsyncKeyState`, install the hooks, then loop on this thread's messages with a 50 ms timer, draining `InputEvent`s into `RingHold` and `ComboHold` and calling `Session::tick`, until `Phase::Done`. The clock decides when the lock ends, never the arrival of a `WM_TIMER`, because other code on the thread can post one.

Both hooks are installed on a dedicated thread that only runs a `GetMessageW` loop. The callbacks do no I/O: they update the tracker, send an `InputEvent` and return, because a late answer makes Windows pass the event on and eventually drop the hook. Mouse buttons and wheel are swallowed everywhere, the ring included (the ring works from the events the hook reports); moves pass. Synthesised = `dwExtraInfo & 0xFFFFFF00 == 0xFF515700`.

- [ ] **Step 1: Implement (the logic it calls is tested in Tasks 3 and 4).**

- [ ] **Step 2: On the owner's go, run `inputpause --lock 10` and check with them:** typing, Win, Alt+Tab, media keys and clicks do nothing, the cursor moves, three- and four-finger touchpad swipes and taps do nothing (this is the first real test of `gestures.rs`; it needs a foreground window, so Task 5 shows one plain black overlay window until Task 6 replaces it), Ctrl+Alt+Del works, holding Ctrl+Shift+U for 2 seconds ends it early, everything returns after 10 seconds, and no modifier is stuck afterwards, including one held while the lock started.

- [ ] **Step 3: Commit `src/platform src/main.rs Cargo.toml Cargo.lock` as "Add the lock process with keyboard and mouse hooks".**

- [ ] **Step 4: Independent review of this task's diff by a fresh subagent; fix what it confirms before Task 6.**

### Task 6: Overlay windows and display-awake

**Files:**
- Create: `src/platform/windows/overlay.rs`, `src/platform/windows/power.rs`
- Modify: `src/i18n.rs` (Task 2 created the `Language` enum)

**Interfaces:**
- Consumes: `set_ring_rects` (Task 5).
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
- Consumes: everything above.

Main window per the spec's sketch: title, one-line description, 1 / 2 / 5 minute buttons, a custom minutes field (accepts whole numbers 1 to 10 only; Pause is disabled while it holds anything else), "Pause input" button, Settings. Pressing Pause: the window shows "Locking in 3..." with Cancel (Esc too); when the countdown ends, `LockClient::start`. While a lock runs the window stays open behind the overlays, repaints every 250 ms and calls `LockClient::poll`; hiding it is unnecessary and risks eframe no longer repainting, which would stop the watchdog. On `Finished` it returns to normal; on `Failed` or `Killed` it says so in one line. Closing the window during a lock is not possible, since input is blocked. Settings view: combo field (validated with `Combo::parse`, error shown inline), language (System / English / Türkçe), Save calls `config::save` and shows an error if both paths fail.

- [ ] **Step 1: Implement.**

- [ ] **Step 2: Run the spec's manual checklist with the owner, on their go, at a 1-minute lock:** non-admin and admin account; an elevated window focused when locking; two monitors; touch screen; touchpad gestures; Alt+Tab, Win, media keys; Ctrl+Alt+Del; ring unlock; combo unlock; a cloth-like press of several keys including the combo does not unlock; ending the process from Task Manager returns input; the watchdog path; custom minutes 0, 11 and "abc" keep Pause disabled. Record any failure as a fix before moving on.

- [ ] **Step 3: Commit `src/app src/main.rs` as "Add the main window and wire the lock flow".**

### Task 9: README and release build

**Files:**
- Create: `README.md`
- Modify: `assets/` (keep `app_icon.ico` as the exe icon via a `build.rs` with the `winresource` crate if the icon still fits; delete the other old images), `REFERENCES.md` (add the tools studied in the design)

- [ ] **Step 1: Write `README.md`: what it is ("pause your keyboard, mouse and touch input while you clean your computer"), download and run, how to resume early, the Known limits list from the spec, how it keeps input safe (the six paths, briefly), build from source (`cargo build --release`), licence. The exe size comes from the release build, not from memory.**

- [ ] **Step 2: `cargo build --release`; run the release exe once through a 1-minute lock with the owner.**

- [ ] **Step 3: Commit as "Add the README and exe icon". Creating the GitHub repo, the tag workflow with attestation and the `v0.1.0` tag follow the `repo-standard` item in `BACKLOG.md`.**
