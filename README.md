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
./scripts/cargo.ps1 run --bin clawdstage-cli '--' probe --help
```

## Run

```powershell
./scripts/cargo.ps1 build --release
./target/release/clawdstage.exe
```

There is no window, only Clawd's icon by the clock. A click opens the menu: settings, pause, start with Windows, quit.

The settings open in your browser, on a page that only this computer can reach. It shows the card as it is now, or an example of each activity, and lets you choose what is on it and which projects are never shown. It speaks English and Turkish. Under "Advanced" you can use a Discord application of your own, whose name then stands on the card instead of ClawdStage.

The first start asks before it touches anything. ClawdStage then adds its hooks to Claude Code's `settings.json` while it runs and takes them out when it ends. If it was killed, starting it again or `clawdstage-cli hooks uninstall` cleans up.

`clawdstage-cli.exe` is the same for a terminal, with tools for testing. `clawdstage-cli managed` is for programs that run ClawdStage in the background, such as Vanta Deck: see [docs/managed-api.md](docs/managed-api.md). The log is `%LOCALAPPDATA%\ClawdStage\clawdstage.log`; the settings are kept in `%APPDATA%\ClawdStage\settings.json`.

## Not affiliated

ClawdStage is an unofficial project. It is not made, endorsed or sponsored by Anthropic or Discord. "Claude" and "Claude Code" are trademarks of Anthropic and are used here only to say what the program works with. The pictures are unofficial fan art, drawn for this project: the character in them, Clawd, is Claude Code's mascot and belongs to Anthropic.

## Licence

[MIT](LICENSE) for the code. It does not cover the pictures of Clawd (`assets/`, the icons and the drawings in `tools/spritegen`): the character is not ours to license.
