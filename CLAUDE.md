# ClawdStage: development rules

Windows-only Rust app that shows coding-agent activity as Discord Rich Presence. The repository (code, comments, docs, commits) is in English.

## Commands
```powershell
./scripts/cargo.ps1 fmt --all --check
./scripts/cargo.ps1 clippy --workspace --all-targets '--' -D warnings
./scripts/cargo.ps1 test --workspace
./scripts/cargo.ps1 run -p spritegen '--' assets/v1   # redraw the GIFs
```
Quote the `'--'`: PowerShell drops a bare one. Plain `cargo` may fail with `LNK1104: msvcrt.lib` when an incomplete Visual Studio is found first; the script loads a complete one. A change is done when all three checks pass.

## Layout
- `crates/clawdstage-core`: everything that can be tested without a window. `identity.rs` is the only place for the app name, the Discord application ID and the image address.
- `crates/clawdstage`: the program.
- `tools/spritegen`: draws the animated GIFs.

## Rules
- `unsafe`, `unwrap`, `expect`, `panic!` and print macros are denied. Errors are `AppError` variants; tests return `Result`. Logging is `tracing`.
- Prompts, commands, file contents and tokens are never stored, logged or published.
- The hook server always answers with an empty 204: a body could approve or deny a permission for the user.
- Discord accepts 5 presence updates per 20 seconds, shared with the user's other apps. Motion comes from the GIFs, not from text updates.
- The mascot is Clawd, as unofficial fan art: drawn by `spritegen`, never copied from official art or other fans' designs, and never the Claude logo. The pictures are not under the MIT licence.
- `assets/v1/index.txt` is compiled into the program. A new scene needs an entry in `SCENES` (spritegen) and phrases in `verbs.rs`; a test compares them.
- A published `assets-v*` tag is never moved or reused; changed art gets a new tag, because every cache on the way keys on the URL.
- Live tests change the user's public Discord profile or their Claude Code settings: ask first, and use constant text.
