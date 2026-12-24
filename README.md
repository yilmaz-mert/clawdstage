# ClawdStage

Shows what your coding agent is doing as an animated Discord Rich Presence card. Native Rust, Windows only.

**Status: early development.** Nothing here is ready to install yet.

- Planned sources: Claude Code in VS Code and in the terminal, version 2.1.335 or later.
- Prompts, commands and file contents are never stored or published. Folder and file names are off by default.

## Build

You need Rust (the version in `rust-toolchain.toml` is picked up automatically) and Visual Studio Build Tools with the x64 C++ toolset.

```powershell
./scripts/cargo.ps1 test --workspace
./scripts/cargo.ps1 run '--' probe --help
```

## Not affiliated

ClawdStage is an unofficial project. It is not made, endorsed or sponsored by Anthropic or Discord. "Claude" and "Claude Code" are trademarks of Anthropic and are used here only to say what the program works with. All artwork in this repository is original.

## Licence

[MIT](LICENSE), code and artwork.
