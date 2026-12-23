# InputPause design

## Intent

InputPause is a free, open-source Windows utility that pauses keyboard, mouse, touchpad and touch-screen input for a few minutes so a laptop or desktop can be wiped clean while it is switched on. It is the vendor-neutral equivalent of HP Easy Clean, which only runs on HP hardware.

The previous incarnation of this repo (a Python/PyInstaller app called Input Lock) was discarded. Its lesson, and the lesson of the most-downloaded open-source tool in this space (Axorax/keylock, Python, whose open issues are "emergency exit not working", "flagged by Malwarebytes / VirusTotal", "media keys still work" and "add a timer"), is that the product lives or dies on one property: **input always comes back**.

A second goal is that the codebase is a vehicle for learning Rust: the owner reads and reviews, the agent writes, so the code should favour idiomatic, explainable Rust over cleverness, and keep `unsafe` Win32 code confined to one small module.

## Goals

- One portable `InputPause.exe`: download, double-click, works. No installer, no admin rights, no driver.
- Clean mode for a fixed time: presets of 1, 2 and 5 minutes, custom value up to 10 minutes.
- While paused: every key a low-level hook can see is swallowed (letters, Win, Alt+Tab, media, volume, F-keys, the unlock combo while it is not complete), mouse/touchpad buttons and wheel are swallowed, touch input lands on a covering overlay, the display does not go to sleep. What Windows or the firmware handles before a hook sees it is documented, not fought (see Known limits).
- Input comes back on several independent paths (see Safety).
- English and Turkish UI, chosen from the system locale.

## Non-goals (v1)

- An indefinite or password-only lock (the toddler / cat scenario). It removes the timer guarantee. Tracked in `BACKLOG.md` under Later.
- Locking a single keyboard (internal vs external), idle auto-lock, lock on startup, tray residency, sounds, themes.
- macOS and Linux. The platform boundary is designed so they can be added later (see Structure), but no partial per-OS code ships now.
- An installer, auto-update, or code signing in the first release.

## Anti-goals

These would make the product a failure even if everything else works:

- Any path that leaves input disabled after the process is gone. Concretely: never disable a device through SetupAPI / Device Manager (a crash leaves it disabled across reboots, as documented by InternalKeyfreeze, and HP Easy Clean's own guide warns touch can stay broken after early exit), never change a persistent system setting to achieve the lock.
- Blocking or trying to block Ctrl+Alt+Del, the power button, or the lid switch.
- Requiring elevation, a kernel driver, or test-signing mode.

## Constraints

- Windows 10 and 11, x64. Rust stable (the toolchain installed on the dev machine); `Cargo.lock` committed.
- The release `.exe` is built by a GitHub Actions tag workflow with a build-provenance attestation, so users can verify where it came from. Size is not a constraint: popular Windows utilities range from 0.2 MB to 290 MB; a few MB is fine.
- Keys that laptop firmware handles itself (some brightness, airplane-mode or keyboard-backlight Fn keys) never reach Windows and cannot be blocked. The README says so.

## Approaches considered

1. **Pure Win32 via the `windows` crate** for everything, including the main window. Full control and the smallest exe, but most of the code becomes `unsafe` Win32 calls, which teaches the Windows API rather than Rust, and the settings UI is laborious.
2. **egui/eframe for the main window, a thin Win32 layer for hooks and the lock overlay.** (Chosen.) The main window is idiomatic Rust; the security-critical part (overlay z-order, swallowing touch, one window per monitor, hooks) stays under direct control in one module. komorebi (15k stars, Rust tiling WM) ships this exact pairing; kanata (8k stars) proves low-level keyboard hooks in Rust.
3. **Slint for the UI, Win32 for hooks.** Nicest declarative UI, but adds a second language to learn and gives no more control over the overlay than egui.

Python was ruled out not for size but for the hook-reliability and antivirus problems above, and because learning Rust is a goal.

## User flow

```
Main window (egui)                       Pre-lock (3 s)                  Locked (every monitor)
+---------------------------+            +----------------------+        +---------------------------+
| InputPause                |            |  Locking in 3...     |        |                           |
| Clean your keyboard and   |  [Pause]   |  [ Cancel ]  (Esc)   |  -->   |          4:32             |
| screen safely.            |  ------->  +----------------------+        |      remaining            |
|  ( 1 min ) (*2 min) (5 min)|                                           |        (  ring  )         |
|  custom: [  ] min (<=10)  |                                            |  hold the ring 3 s, or    |
|  [ Pause input ]          |                                            |  hold Ctrl+Shift+U 2 s    |
|  Settings                 |                                            |  to resume early          |
+---------------------------+                                            +---------------------------+
```

- **Pre-lock:** a 3-second countdown that the user can cancel with the button or Esc, so hands can leave the keyboard. Input is not blocked yet.
- **Locked:** a black, borderless, topmost window covers each monitor including the taskbar. Black is deliberate: dust and smudges on the screen become visible. The remaining time is large; the unlock ring and the key-combo hint are bright enough to read at low brightness. The cursor still moves (it is needed to reach the ring); clicks and wheel are swallowed everywhere except on the ring.
- **Resume:** when the timer reaches zero, or an early unlock completes, the overlays close, the hooks are removed and the lock process exits, leaving the main window as it was.

## Unlock and safety

Input comes back on any of these, independently:

1. **Timer end.** Always armed; the maximum is 10 minutes.
2. **Hold the ring.** Left button held on the ring for 3 seconds with the cursor staying inside the ring; leaving it or releasing cancels. A cloth sweeping the touchpad cannot complete this. Only real mouse or touchpad input counts: clicks that Windows synthesises from touch or pen (marked in the event's extra info with the `MI_WP_SIGNATURE` value) are ignored, because a cloth resting on the touch screen over the ring is the likeliest accidental unlock while wiping the screen. A touch-only device with no keyboard therefore has no early unlock and resumes on the timer, which is at most 10 minutes. (Agent's call.)
3. **Hold the key combo.** The configured combo (default Ctrl+Shift+U, changeable in Settings, must contain at least one modifier and one non-modifier) held for 2 seconds while no other key is down. A cloth pressing several keys at once cannot complete this.
4. **Lock process exit.** The lock runs in its own process, and low-level hooks belong to the process that installed them: if it crashes or is killed, Windows removes them and the overlay windows disappear with it.
5. **Watchdog.** The main app starts the lock process and waits for it. If the lock process is still alive a few seconds after its deadline, the main app terminates it, which triggers path 4. This covers a hung lock whose topmost overlay would otherwise keep covering the screen. The lock process also carries its own last resort for when the main app is gone: a second thread that ends the process 10 seconds after the deadline, whatever the main thread is doing.
6. **Ctrl+Alt+Del** ends the lock. Windows always opens its screen, whatever the hooks do, and it is the keys people try when a machine seems stuck. UAC prompts do not end the lock.
7. **The session gets locked**, by Win+L or otherwise. Measured: the hooks also blocked the sign-in screen's front page, so the user could not get back in until the lock ended.

On unlock, keys that are physically still held must not end up "stuck" in other apps: the hook keeps swallowing key-ups for keys whose key-downs it swallowed until they are released (or 5 seconds pass), then removes itself. Keys already down when the lock starts are the mirror case: their auto-repeats are swallowed, but their key-ups pass.

While locked, `SetThreadExecutionState` keeps the display awake; it is cleared on unlock.

## Structure

- `src/main.rs`: argument parsing; without arguments it opens the main window, with `--lock` it runs the lock process. One exe, two roles.
- `src/app/`: the egui main window and settings. Plain Rust.
- `src/session.rs`: the lock process's state machine (Locked, Releasing, Done) and the timer. Plain Rust, unit-tested, no Win32.
- `src/lock_client.rs`: the main window's side of the lock: starts the lock process and acts as its watchdog.
- `src/unlock.rs`: hold-to-unlock detection for the ring and the key combo, fed with abstract events and timestamps. Plain Rust, unit-tested.
- `src/platform/windows/`: the only place with `unsafe`: keyboard and mouse low-level hooks, overlay windows per monitor, display-awake, and the lock process's message loop. Exposes a small safe interface that `session.rs` drives.
- `src/config.rs`: settings (duration, combo, language) as a TOML file beside the exe if writable, otherwise in `%APPDATA%\InputPause`.
- `src/i18n.rs`: English and Turkish strings.

The platform module is the seam where macOS and Linux would plug in later.

## Testing

- Unit tests for `session.rs`, `unlock.rs` and combo parsing: these hold the logic that decides when input returns.
- A manual checklist run on real hardware before each release: non-admin and admin account; an elevated window focused when locking; two monitors; touch screen; touchpad with three- and four-finger gestures; Alt+Tab, Win, media keys; Ctrl+Alt+Del; killing the process from Task Manager; the watchdog path (simulated hang via a debug flag).

## Known limits

Policy, decided by the owner: what cannot be blocked without a driver, elevation or a persistent system change is written in the README's limitations section (and becomes a `BACKLOG.md` Later item only if a real fix appears); it does not block a release and gets no workaround code. This matches the most mature prior art (omarchy-keyboard-cleaner documents firmware keys as unblockable) and avoids the device-disable route that HP Easy Clean and Numb take.

Known members of this list:

- **Win+L** locks the session before any hook can stop it, and that ends the lock (see Unlock and safety).
- **Firmware Fn keys** (some brightness, airplane-mode, keyboard-backlight keys).
- **Elevated windows and UAC prompts.** A non-elevated hook cannot see input aimed at a higher-integrity window, and the secure desktop sits above every overlay. The overlay is brought to the foreground when the lock starts, which covers the usual case; the remaining gap is documented, because the only fix (`uiAccess`) needs a signed, installed, elevated build. (Agent's call, consistent with the no-admin, no-installer goals.)
- **Touchpad three- and four-finger gestures on Windows versions without `TouchpadGesturesController`.** Where `TouchpadGesturesController::IsSupported()` is true, the lock process registers for these gestures and ignores them: Windows routes them to the foreground process instead of its own handler, and nothing persists after the process ends. Confirmed on the development machine: three- and four-finger swipes did nothing during a lock. Without that API they get through, as measured in the spike. See https://learn.microsoft.com/en-us/windows/win32/input-precisiontouchpad/touchpadgesturescontroller.
- **Touch-screen edge swipes.** Unmeasured, because the development machine showed no touch input; Numb documents that an overlay does not stop them.

## Spike findings (2026-12-23, Windows 11 25H2)

- **The lock must run in a process without eframe.** With hooks on eframe's UI thread the keyboard hook saw no key at all. On a dedicated thread in the same process it saw the Win key and returned "swallow", yet Start still opened, with or without AutoHotkey's `vkE8` mask key. In a child process that never starts eframe, Win, Alt+Tab and clicks were all blocked with no mask key. The likely mechanism, documented in LoomDesktop's source, is that Windows skips a process's low-level keyboard hook when the same process registers keyboard Raw Input and owns the foreground window, and winit registers it; the spike did not isolate that cause from the rest of eframe.
- **Hooks live on a dedicated thread that only pumps messages**, the pattern padlock uses, because Windows passes events on and silently drops a hook whose thread answers too late.
- **Ordinary touchpad clicks carry no touch marker**, so the ring accepts them. The marker on touch-screen clicks is unmeasured here.
- **The exe is about 9 MB** with eframe and the size-optimised release profile.

## Repository

The old GitHub repo and its hand-built v0.1.0 release were deleted; this is a fresh start with no history to keep. The first Rust release is tagged `v0.1.0` in a new GitHub repo named `inputpause`. Once the implementation plan is written and before any code, the local folder moves from `input-lock` to `inputpause` with the `ai-sessions` tool so agent history follows it. `AGENTS.md`, `BACKLOG.md` and `README.md` are rewritten for the Rust app as part of this work; `assets/app_icon.ico` is reused if it still fits, the other old assets are dropped.

## Left to the builder

- GDI vs Direct2D for drawing the overlay; exact visual styling.
- Crate choices beyond eframe and `windows` (argument parsing, TOML, locale detection).
- How the watchdog finds its deadline margin (a few seconds).
- The tag workflow and attestation details, following the owner's repo standard.
