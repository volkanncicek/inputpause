# Backlog

## Now

- [ ] **Use the app for real for a while before the release.** On 2026-12-25, after really wiping the keyboard, `l`, `o` and other letters did not type on the password screen for about a minute and a half. Known since: the password screen drops most letters while Win is held, and after Win+L during a pause Windows was left counting the L as down, because the lock swallowed its key-up; that is fixed. Not known: whether that was the cause that day, or the cloth or moisture held Win down. No program can see or test the password screen. Next: keep wiping with it. If it happens again, check first that nothing rests on Win, then press both Win keys once, and note whether that helped.

## Next

- [ ] **Build InputPause v0.1.0 from the design.** The Rust rewrite described in `docs/superpowers/specs/2026-12-18-inputpause-design.md`. The plan is `docs/superpowers/plans/2026-12-23-inputpause-v0.1.0.md`. Next: its first unchecked task.

## Later

- [ ] **Protect `main` with the default-branch ruleset.** The rest of the repo standard's settings are on. This one (no deletion, no force push, linear history, squash-only PRs, strict checks `hooks`, `test`, `zizmor`) rejects a direct push, which is how work lands here today. Next: copy it from claude-code-workspaces. **Trigger:** v0.1.0 is released, or someone else opens a pull request.
- [ ] **Move to wgpu 31 together with egui.** `wgpu` is here only to choose eframe's graphics path, so both must use the same major; bumping wgpu alone fails to compile with mismatched types. Dependabot was told to skip this major. Next: raise `eframe` and `wgpu` in one change and check the lock window on the Intel GPU. **Trigger:** an `eframe` release whose `egui-wgpu` depends on wgpu 31.
- [ ] **Indefinite lock for children and pets.** A lock with no timer that only the unlock combo ends, which tools like KidKeyLock and baby-lock offer. Left out of v1 because it removes the timer guarantee that input always comes back. **Trigger:** released users ask for it in issues.
- [ ] **Sign the release exe.** An unsigned exe gets a SmartScreen warning. SignPath Foundation signs open-source projects for free but turns down projects with little traction; Certum's open-source certificate is the paid fallback; Azure Artifact Signing is closed to individuals outside the US and Canada. **Trigger:** the repo has enough users for a SignPath application, or SmartScreen reports become the top issue.
- [ ] **Ignore keys that never send a key-up in the unlock combo.** Some laptop hotkeys may send only a key-down; such a key counts as held, so the combo stops matching until the timer ends (the button still works). The lock process prints `ended without a key-up for [...]` when this happens. Fix: ignore other keys with no key-down in the last ten seconds. **Trigger:** that message shows up on real hardware, or a user reports a dead combo.
- [ ] **Check the lock on a touch-screen device.** Whether touch reaches the overlay, whether edge swipes get through, and whether touch clicks carry the marker the unlock button ignores are all unmeasured. **Trigger:** a Windows touch-screen device is at hand, or a user reports it.
- [ ] **Draw the main window without egui.** Nearly all of the app's memory is egui's graphics layer; the lock process, plain Win32, needs a small fraction of it. Drawing the window with GDI+ as the lock screen does would close most of that gap, at the price of writing the settings, the key movement, keyboard focus and screen-reader support by hand. OpenGL would also use less, but does not start on some remote desktops and virtual machines. **Trigger:** users complain about memory, or the app starts to stay open in the background.
