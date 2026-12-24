# Security

## Reporting a vulnerability

Report privately through GitHub: **[Security → Report a vulnerability](https://github.com/volkanncicek/inputpause/security/advisories/new)**. Please do not open a public issue for a security problem.

This is a small single-maintainer project. Expect an acknowledgement within a week, and a fix released as a new version once the problem is confirmed. The advisory is published with the fix; if no fix has shipped 90 days after your report, you are free to disclose it yourself.

## What the app touches

- **Keyboard and mouse input, only during a pause.** While the screen is black it sees every key, click and pointer movement, and uses them for one thing: to recognise the ways to resume. It stores and sends none of them. If a key never comes up again, its code is printed to standard error.
- **Keys pressed while Settings records new resume keys.** Only the finished combination is kept.
- **One settings file,** `inputpause.toml`, beside the exe or in `%APPDATA%\InputPause`: minutes, resume keys and language.
- **No network, no administrator rights, no driver, no Windows settings.**

## Scope

In scope: input that stays blocked after a pause should have ended, keys that are stored or leave the process, and a release file that was not built by this repository's workflow. InputPause is not a security lock: anyone at the computer can end a pause with Ctrl+Alt+Del, by design.
