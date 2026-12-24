# Contributing

Bug reports and small fixes are welcome. For anything larger, open an issue first; `BACKLOG.md` lists what is planned and why some things wait.

You need Windows and a current stable [Rust](https://rustup.rs). `AGENTS.md` describes how the app is put together and the rules a change must keep. The first is that input always comes back.

Before a pull request, run what CI runs:

```sh
cargo clippy --all-targets -- -D warnings
cargo test
uvx prek run --all-files
```

A change to the lock itself also needs trying out by hand. Start with `cargo run -- --lock 10`, which blacks out the screen and blocks your input for ten seconds.
