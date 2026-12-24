# ClawdStage

Shows what your coding agent is doing as an animated Discord Rich Presence card. Native Rust, Windows only.

<table>
  <tr>
    <td align="center"><img src="assets/v1/thinking-hatching-wizard.gif" width="150" alt="Clawd: thinking"><br>Thinking</td>
    <td align="center"><img src="assets/v1/coding-laptop-headphones.gif" width="150" alt="Clawd: editing code"><br>Editing code</td>
    <td align="center"><img src="assets/v1/exploring-magnifier-detective.gif" width="150" alt="Clawd: exploring files"><br>Exploring files</td>
    <td align="center"><img src="assets/v1/terminal-rocket-astronaut.gif" width="150" alt="Clawd: running a command"><br>Running a command</td>
  </tr>
  <tr>
    <td align="center"><img src="assets/v1/swarm-herding-cowboy.gif" width="150" alt="Clawd: several agents at work"><br>Several agents at work</td>
    <td align="center"><img src="assets/v1/waiting-question-cat.gif" width="150" alt="Clawd: waiting for you"><br>Waiting for you</td>
    <td align="center"><img src="assets/v1/reporting-disco-sunglasses.gif" width="150" alt="Clawd: done"><br>Done</td>
    <td align="center"><img src="assets/v1/idle-beach-sunglasses.gif" width="150" alt="Clawd: taking a break"><br>Taking a break</td>
  </tr>
</table>

Clawd has 41 scenes and a wardrobe, 155 pictures in all. One is picked at random whenever the activity changes, with words to match: `✻ Consulting the duck…`, `✻ Knitting functions…`.

**Status: early development.** It runs from source; there is no installer yet.

- Works with Claude Code in VS Code and in the terminal, version 2.1.335 or later.
- The card shows the project's folder name. Subfolder and file names are off by default.
- Prompts, commands and file contents are never stored or published.

## Build

You need Rust (the version in `rust-toolchain.toml` is picked up automatically) and Visual Studio Build Tools with the x64 C++ toolset.

```powershell
./scripts/cargo.ps1 test --workspace
./scripts/cargo.ps1 run '--' probe --help
```

## Run

```powershell
./scripts/cargo.ps1 build --release
./target/release/clawdstage.exe hooks install   # once: allow it to add its hooks
./target/release/clawdstage.exe run             # until Ctrl+C
```

While it runs, its hooks are in Claude Code's `settings.json`. They are taken out when it ends, and `hooks uninstall` removes them for good.

## Not affiliated

ClawdStage is an unofficial project. It is not made, endorsed or sponsored by Anthropic or Discord. "Claude" and "Claude Code" are trademarks of Anthropic and are used here only to say what the program works with. The pictures are unofficial fan art, drawn for this project: the character in them, Clawd, is Claude Code's mascot and belongs to Anthropic.

## Licence

[MIT](LICENSE) for the code. It does not cover the pictures of Clawd (`assets/` and the drawings in `tools/spritegen`): the character is not ours to license.
