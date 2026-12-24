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

ClawdStage is an unofficial project. It is not made, endorsed or sponsored by Anthropic or Discord. "Claude" and "Claude Code" are trademarks of Anthropic and are used here only to say what the program works with. The pictures are unofficial fan art, drawn for this project: the character in them, Clawd, is Claude Code's mascot and belongs to Anthropic.

## Licence

[MIT](LICENSE) for the code. It does not cover the pictures of Clawd (`assets/` and the drawings in `tools/spritegen`): the character is not ours to license.
