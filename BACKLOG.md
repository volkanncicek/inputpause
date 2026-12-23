# Backlog

## Next

- [ ] **Build InputPause v0.1.0 from the design.** The Rust rewrite described in `docs/superpowers/specs/2026-12-18-inputpause-design.md`. Next: write the implementation plan, move this folder to `inputpause` with `ai-sessions`, then start with the spike the design lists under open risks.
- [ ] **Bring the repo to the repo standard (`repo-standard` skill).** The release `.exe` must come from a tag workflow with a build-provenance attestation, plus the skill's CI, hooks, Dependabot and SECURITY.md for a Rust desktop app. Next: load the skill once the new GitHub repo exists, show the plan, apply one concern per commit.

## Later

- [ ] **Indefinite lock for children and pets.** A lock with no timer that only the unlock combo ends, which tools like KidKeyLock and baby-lock offer. Left out of v1 because it removes the timer guarantee that input always comes back. **Trigger:** released users ask for it in issues.
- [ ] **Sign the release exe.** An unsigned exe gets a SmartScreen warning. SignPath Foundation signs open-source projects for free but turns down projects with little traction; Certum's open-source certificate is the paid fallback; Azure Artifact Signing is closed to individuals outside the US and Canada. **Trigger:** the repo has enough users for a SignPath application, or SmartScreen reports become the top issue.
