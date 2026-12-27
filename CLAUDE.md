# ClawdStage: development rules

Windows-only Rust app that shows coding-agent activity as Discord Rich Presence. The repository (code, comments, docs, commits) is in English.

## Commands
```powershell
./scripts/cargo.ps1 fmt --all --check
./scripts/cargo.ps1 clippy --workspace --all-targets '--' -D warnings
./scripts/cargo.ps1 test --workspace
node --test "scripts/*.test.mjs"                                          # the release scripts
./scripts/cargo.ps1 run -p spritegen '--' pictures assets/v1              # redraw the GIFs
./scripts/cargo.ps1 run -p spritegen '--' icons crates/clawdstage/icons   # redraw the icons
./scripts/licences.ps1 target/licences                                    # licences for a release
```
Quote the `'--'`: PowerShell drops a bare one. Plain `cargo` may fail with `LNK1104: msvcrt.lib` when an incomplete Visual Studio is found first; the script loads a complete one. A change is done when all four checks pass.

## Layout
- `crates/clawdstage-core`: everything that can be tested without a window. `identity.rs` is the only place for the app name, the Discord application ID and the image address.
- `crates/clawdstage-core/src/page.rs` and `page/`: the control API and the settings page on top of it, served on a port and with a key that are new at every start. Plain HTML, CSS and JS, compiled in. All its words are in `texts.json`, in English and Turkish; a test compares the two.
- `crates/clawdstage-core/src/repository.rs` and `crates/clawdstage/src/github.rs`: the public page of the shown project, for the project button. Never asked for a project that is hidden or whose name is not shown, never logged.
- `docs/managed-api.md`: the contract with programs that run `clawdstage-cli managed`. A change to the API, the greeting on stdout or the way it ends is a change to this file, and may break them.
- `.github/workflows/release.yml`: a tag `v<version>` becomes a GitHub Release. The tag has to be the version of `Cargo.toml`. It is public at once. Published files are never replaced: Vanta Deck checks their checksums.
- `scripts/release-manifest.mjs`: writes `clawdstage.json`, by which Vanta Deck finds a new version, and checks its signature against `release.pub` before anything is published. The private key is never in this repository; the workflow gets it as a secret of the GitHub environment `release`. Never ask for it, look for it or print it.
- `scripts/packages.mjs`: writes the manifests for Scoop and WinGet that every release carries. They are handed in there by hand: `docs/packaging.md`.
- `crates/clawdstage`: two programs around one library. `clawdstage` is the icon by the clock (`tray.rs`, no console, logs to a file); `clawdstage-cli` is the same work in a terminal.
- `tools/spritegen`: draws the animated GIFs and the icons.

## Rules
- `unsafe`, `unwrap`, `expect`, `panic!` and print macros are denied. Windows is called through `winsafe`. Errors are `AppError` variants; tests return `Result`. Logging is `tracing`.
- Prompts, commands, file contents and tokens are never stored, logged or published.
- The hook server always answers with an empty 204: a body could approve or deny a permission for the user.
- The settings page answers only to its own `Host`, `Origin` and key, loads nothing but its own files and the pictures, and puts text in as text, never as HTML.
- Discord accepts 5 presence updates per 20 seconds, shared with the user's other apps. Motion comes from the GIFs, not from text updates.
- The mascot is Clawd, as unofficial fan art: drawn by `spritegen`, never copied from official art or other fans' designs, and never the Claude logo. The pictures are not under the MIT licence.
- `assets/v1/index.txt` is compiled into the program. A new scene needs an entry in `SCENES` (spritegen) and phrases in `verbs.rs`; a test compares them.
- A published `assets-v*` tag is never moved or reused; changed art gets a new tag, because every cache on the way keys on the URL.
- Live tests change the user's public Discord profile or their Claude Code settings: ask first, and use constant text.
