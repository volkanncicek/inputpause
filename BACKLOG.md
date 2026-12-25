# Backlog

## Now

- [ ] **Find out why some letters did not type on the sign-in screen after a pause, before any release.** Seen once, on 2026-12-25, while really wiping the keyboard during a pause: the session got locked, and on the password screen `l`, `o` and a few other letters did not type for about a minute and a half, neither from the keyboard nor from the on-screen keyboard. Then it went away by itself. The app did not crash and printed no warning. Best guess, not proven: Win+L pressed by the cloth, with Windows then still counting Win as held, so letters that have a Win shortcut were taken as shortcuts. The app cannot repair anything on the password screen, because that is a separate desktop, so the fix has to act before the session locks. Next: a build that logs key events and session changes with times, then lock the session during a pause with different orders of pressing and releasing Win, L and O. If the guess holds, make sure Windows sees Win go up before or as the pause ends.

## Next

- [ ] **Build InputPause v0.1.0 from the design.** The Rust rewrite described in `docs/superpowers/specs/2026-12-18-inputpause-design.md`. The plan is `docs/superpowers/plans/2026-12-23-inputpause-v0.1.0.md`. Next: its first unchecked task.
- [ ] **Bring the repo to the repo standard (`repo-standard` skill).** The release `.exe` must come from a tag workflow with a build-provenance attestation, plus the skill's CI, hooks, Dependabot and SECURITY.md for a Rust desktop app. Next: load the skill once the new GitHub repo exists, show the plan, apply one concern per commit.

## Later

- [ ] **Indefinite lock for children and pets.** A lock with no timer that only the unlock combo ends, which tools like KidKeyLock and baby-lock offer. Left out of v1 because it removes the timer guarantee that input always comes back. **Trigger:** released users ask for it in issues.
- [ ] **Sign the release exe.** An unsigned exe gets a SmartScreen warning. SignPath Foundation signs open-source projects for free but turns down projects with little traction; Certum's open-source certificate is the paid fallback; Azure Artifact Signing is closed to individuals outside the US and Canada. **Trigger:** the repo has enough users for a SignPath application, or SmartScreen reports become the top issue.
- [ ] **Ignore keys that never send a key-up in the unlock combo.** Some laptop hotkeys may send only a key-down; such a key counts as held, so the combo stops matching until the timer ends (the button still works). The lock process prints `ended without a key-up for [...]` when this happens. Fix: ignore other keys with no key-down in the last ten seconds. **Trigger:** that message shows up on real hardware, or a user reports a dead combo.
- [ ] **Check the lock on a touch-screen device.** Whether touch reaches the overlay, whether edge swipes get through, and whether touch clicks carry the marker the unlock button ignores are all unmeasured. **Trigger:** a Windows touch-screen device is at hand, or a user reports it.
- [ ] **Draw the main window without egui.** Nearly all of the app's memory is egui's graphics layer; the lock process, plain Win32, needs a small fraction of it. Drawing the window with GDI+ as the lock screen does would close most of that gap, at the price of writing the settings, the key movement, keyboard focus and screen-reader support by hand. OpenGL would also use less, but does not start on some remote desktops and virtual machines. **Trigger:** users complain about memory, or the app starts to stay open in the background.
