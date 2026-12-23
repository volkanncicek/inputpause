# InputPause v0.1.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build InputPause, a portable Windows exe that pauses keyboard, mouse, touchpad and touch input for a chosen time so the machine can be cleaned, and that always gives input back.

**Architecture:** Plain-Rust core (`session`, `unlock`, `keys`, `config`, `i18n`) holds every decision about when input returns and is unit-tested without Win32. `platform/windows` is the only `unsafe` module: low-level hooks, one overlay window per monitor, display-awake and the watchdog process. An eframe/egui main window drives the core and the platform layer on the UI thread.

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

### Task 0: Spike (throwaway, outside the repo)

Settles the three open risks the spec lists before any real code. Lives in the session scratchpad, is never committed, and is deleted when the findings are recorded.

**Files:**
- Create: `<scratchpad>/spike/` (a `cargo new` binary)
- Modify: `docs/superpowers/specs/2026-12-18-inputpause-design.md` (record findings only)

- [ ] **Step 1: Build a minimal eframe window that, on a button press, opens a black topmost borderless Win32 window over each monitor and installs `WH_KEYBOARD_LL` and `WH_MOUSE_LL` hooks on the same thread, swallowing everything, and removes all of it after 10 seconds.**

- [ ] **Step 2: Tell the owner what will happen (screens go black, input stops, everything returns after 10 seconds or with Ctrl+Alt+Del) and run it only after the owner says go.**

- [ ] **Step 3: With the owner, record:** (a) whether eframe repaints and the hooks fire while both share the thread; (b) whether three- and four-finger touchpad gestures and touch-screen edge swipes get through; (c) the `cargo build --release` exe size; (d) whether `MSLLHOOKSTRUCT.dwExtraInfo & 0xFFFFFF00 == 0xFF515700` identifies touch-synthesised clicks on this hardware.

- [ ] **Step 4: Write the findings into the spec** (gestures that get through go into Known limits; if the hooks cannot share eframe's thread, the spec gets a dedicated hook thread with its own message loop and Task 5 follows that). Commit the spec change.

- [ ] **Step 5: Delete the spike folder.**

### Task 1: Crate skeleton and command line

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/cli.rs`
- Modify: `AGENTS.md` (rewrite for the Rust app: run, test, build, layout, the critical rules kept from the old file)

**Interfaces:**
- Produces: `enum Mode { App, Watchdog { parent_pid: u32, deadline_unix_ms: u64 } }` and `fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Mode, String>` in `src/cli.rs`.

- [ ] **Step 1: `cargo init --name inputpause`, then `cargo add eframe windows toml sys-locale` and `cargo add serde --features derive`; add the `windows` features as later tasks need them. Release profile: `lto = true`, `codegen-units = 1`, `strip = true`, `opt-level = "z"`; `#![windows_subsystem = "windows"]` in `main.rs`.**

- [ ] **Step 2: Write failing tests in `src/cli.rs`:** `no_args_is_app` (`parse_args(["inputpause"])` → `Mode::App`), `watchdog_args` (`["x","--watchdog","1234","1700000000000"]` → `Watchdog { parent_pid: 1234, deadline_unix_ms: 1700000000000 }`), `watchdog_missing_value_is_error`, `unknown_flag_is_error`.

- [ ] **Step 3: Run `cargo test cli` → FAIL. Implement `parse_args`. Run again → PASS.**

- [ ] **Step 4: `main.rs` dispatches on `Mode` (the watchdog branch is a `todo!()` until Task 7; the app branch opens an empty eframe window titled "InputPause"). `cargo run` shows the window.**

- [ ] **Step 5: Rewrite `AGENTS.md`; commit `Cargo.toml Cargo.lock src AGENTS.md` as "Add the Rust crate skeleton and command-line parsing".**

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
- Produces: `enum Phase { Idle, PreLock { ends: Instant }, Locked { deadline: Instant }, Releasing }`, `struct Session` with `fn new() -> Self`, `fn phase(&self) -> &Phase`, `fn start(&mut self, duration: Duration, now: Instant)`, `fn cancel(&mut self)` (only from `PreLock`), `fn unlock(&mut self)` (from `Locked` → `Releasing`), `fn released(&mut self)` (from `Releasing` → `Idle`), `fn tick(&mut self, now: Instant) -> Option<Transition>`, `enum Transition { Lock, Release }`, `fn remaining(&self, now: Instant) -> Option<Duration>`. Time is always passed in, never read inside, so tests are deterministic.

- [ ] **Step 1: Failing tests:** `start_enters_prelock_for_3s`, `tick_after_prelock_locks_and_returns_lock` (deadline = prelock end + duration), `cancel_in_prelock_returns_idle`, `cancel_while_locked_is_ignored`, `tick_past_deadline_returns_release`, `tick_long_after_deadline_releases_at_once` (now = deadline + 1 hour, the sleep/resume case), `unlock_moves_to_releasing`, `released_returns_idle`, `start_while_locked_is_ignored`, `remaining_counts_down`.

- [ ] **Step 2: Run `cargo test session` → FAIL; implement; run → PASS.**

- [ ] **Step 3: Commit `src/session.rs src/main.rs` as "Add the lock session state machine".**

### Task 4: Unlock detectors and key tracking

**Files:**
- Create: `src/unlock.rs`, `src/keys.rs`

**Interfaces:**
- Consumes: `Combo`, `Combo::modifier_vks` (Task 2).
- Produces in `unlock.rs`: `struct RingHold` with `fn pointer(&mut self, ev: PointerEvent, now: Instant)` and `fn complete(&self, now: Instant) -> bool` (3 s); `enum PointerEvent { Down { inside: bool, synthesized: bool }, Up, Move { inside: bool } }`. `struct ComboHold` with `fn new(combo: Combo) -> Self`, `fn key(&mut self, held: &HashSet<u16>, now: Instant)` and `fn complete(&self, now: Instant) -> bool` (2 s).
- Produces in `keys.rs`: `struct KeyTracker` with `fn down(&mut self, vk: u16) -> Verdict`, `fn up(&mut self, vk: u16) -> Verdict`, `fn held(&self) -> &HashSet<u16>`, `fn start_swallowing(&mut self)`, `fn stop_swallowing(&mut self)`, `fn all_swallowed_released(&self) -> bool`; `enum Verdict { Swallow, Pass }`. While swallowing, every key-down is swallowed and remembered; a key-up is swallowed only if its key-down was swallowed; after `stop_swallowing`, remembered keys' key-ups are still swallowed until released.

- [ ] **Step 1: Failing tests in `unlock.rs`:** `ring_hold_3s_completes`, `ring_released_early_resets`, `ring_leaving_cancels`, `ring_down_outside_never_starts`, `ring_synthesized_touch_ignored`, `combo_hold_2s_completes`, `combo_with_extra_key_never_completes` (combo + `0x41` held), `combo_partial_never_completes`, `combo_release_resets_timer`, `combo_left_or_right_modifier_counts` (`0xA2` left Ctrl and `0xA3` right Ctrl both satisfy ctrl).

- [ ] **Step 2: Failing tests in `keys.rs`:** `swallowed_down_swallows_its_up`, `key_held_before_lock_passes_its_up` (down before `start_swallowing`, up after → `Pass`), `after_stop_remembered_ups_still_swallowed`, `after_stop_new_keys_pass`, `all_swallowed_released_tracks_state`, `held_reflects_physical_state`.

- [ ] **Step 3: Run `cargo test unlock keys` → FAIL; implement; run → PASS.**

- [ ] **Step 4: Commit `src/unlock.rs src/keys.rs src/main.rs` as "Add hold-to-unlock detectors and key tracking".**

### Task 5: Low-level hooks

**Files:**
- Create: `src/platform/mod.rs`, `src/platform/windows/mod.rs`, `src/platform/windows/hooks.rs`

**Interfaces:**
- Consumes: `KeyTracker`, `Verdict` (Task 4).
- Produces: `struct Hooks` with `fn install(sink: std::sync::mpsc::Sender<InputEvent>) -> windows::core::Result<Hooks>`, `fn set_blocking(&self, on: bool)`, `fn release(&self)` (calls `KeyTracker::stop_swallowing`), `fn all_swallowed_released(&self) -> bool`, and `Drop` that unhooks both hooks. `enum InputEvent { Key { held: HashSet<u16> }, Pointer(PointerEvent) }`, reusing Task 4's `PointerEvent`: the hook knows the ring rectangles, so it computes `inside` and `synthesized` itself and the app only forwards the event to `RingHold`.

The hook procedures must return within the system hook timeout, so they only update a `thread_local!` state (`RefCell<KeyTracker>`, blocking flag), send an `InputEvent`, and return; no allocation-heavy work, no locks shared with other threads. While blocking: keyboard verdicts come from `KeyTracker`; mouse buttons and wheel are swallowed, moves pass (the cursor must reach the ring), and the left button passes only when the point is inside the ring rectangle the overlay registers (Task 6 sets it through `fn set_ring_rects(rects: Vec<RECT>)`). Synthesised = `dwExtraInfo & 0xFFFFFF00 == 0xFF515700`, as measured in Task 0.

- [ ] **Step 1: Implement `Hooks` (no unit tests: the logic it calls is tested in Task 4).**

- [ ] **Step 2: Add a debug-only menu item in the main window, "Hook test (10 s)", that installs the hooks with blocking on and removes them after 10 seconds. Tell the owner what will happen, run it on their go, and check with them: typing does nothing, Win and Alt+Tab do nothing, clicks do nothing, the cursor moves, Ctrl+Alt+Del still works, everything returns after 10 seconds, no modifier is stuck afterwards.**

- [ ] **Step 3: Commit `src/platform src/main.rs Cargo.toml Cargo.lock` as "Add keyboard and mouse low-level hooks".**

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

- [ ] **Step 3: Extend the debug "Hook test" to show the overlays as well. Run it on the owner's go and check: every monitor black including the taskbar, time and ring visible, touching the touch screen does nothing, unplugging or plugging a monitor keeps every screen covered, the display does not dim during a 10-second test with a short screen timeout.**

- [ ] **Step 4: Commit `src/platform src/i18n.rs src/main.rs Cargo.toml Cargo.lock` as "Add per-monitor overlays, display-awake and UI strings".**

### Task 7: Watchdog

**Files:**
- Create: `src/platform/windows/watchdog.rs`
- Modify: `src/main.rs` (replace the Task 1 `todo!()`)

**Interfaces:**
- Consumes: `Mode::Watchdog` (Task 1).
- Produces: `fn spawn(deadline: SystemTime) -> std::io::Result<()>` (starts `current_exe() --watchdog <own pid> <deadline_unix_ms + 5000>` detached), `fn run(parent_pid: u32, deadline_unix_ms: u64) -> !` (opens the parent with `SYNCHRONIZE | PROCESS_TERMINATE`; waits until the deadline; if the parent is still alive, terminates it; exits 0). A parent that exits normally ends the wait early. The watchdog uses wall-clock time so a sleep during the lock does not stretch it.

- [ ] **Step 1: Implement; add a debug-only `--debug-hang-after-lock` flag that makes the UI thread sleep forever right after locking.**

- [ ] **Step 2: Run a 1-minute lock with the hang flag on the owner's go; check the process disappears about 5 seconds after the deadline and input returns. Run a normal lock and check the watchdog exits when the app exits (Task Manager shows no leftover `InputPause.exe`).**

- [ ] **Step 3: Commit `src/platform/windows/watchdog.rs src/main.rs` as "Add the watchdog process that ends a hung lock".**

### Task 8: Main window and wiring

**Files:**
- Create: `src/app/mod.rs`, `src/app/settings_view.rs`
- Modify: `src/main.rs` (remove the debug hook test; keep `--debug-hang-after-lock` in debug builds only)

**Interfaces:**
- Consumes: everything above.

Main window per the spec's sketch: title, one-line description, 1 / 2 / 5 minute buttons, a custom minutes field (accepts whole numbers 1 to 10 only; Pause is disabled while it holds anything else), "Pause input" button, Settings. Pressing Pause: `Session::start`, the window shows "Locking in 3..." with Cancel (Esc too). On `Transition::Lock`: `watchdog::spawn`, `keep_display_awake(true)`, `Hooks::set_blocking(true)`, `Overlays::show`, hide the main window. Each frame (request a repaint every 100 ms while not idle): drain `InputEvent`s into `RingHold` and `ComboHold`, `Session::tick`, `Overlays::update`. On ring or combo complete: `Session::unlock`. On `Transition::Release` or unlock: `Hooks::release`, drop overlays, `keep_display_awake(false)`; when `all_swallowed_released()` drop the hooks, `Session::released`, show the main window. Settings view: combo field (validated with `Combo::parse`, error shown inline), language (System / English / Türkçe), Save calls `config::save` and shows an error if both paths fail.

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
