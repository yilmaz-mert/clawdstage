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

Clawd has 53 scenes and a wardrobe, 200 pictures in all. One is picked at random whenever the activity changes, with words to match: `Consulting the duck… ✻`, `Knitting functions… ✽`.

**Status: early development.** There is a program to download, but no installer yet.

- Needs the Discord app for Windows, open on the same computer. Discord in the browser is not enough.
- Works with Claude Code in VS Code and in the terminal, version 2.1.335 or later.
- The card comes with your first message and stays as long as Claude Code is open, also while it does nothing. The settings can hide an idle card after 5 or 30 minutes.
- The card shows the project's folder name. Subfolder and file names are off by default.
- Up to two buttons under the card, also off by default: to ClawdStage, to the project on GitHub if it is public, or to an address of your own, such as your GitHub profile. For the project button, ClawdStage asks GitHub whether everybody can see the project; it never asks about hidden ones.
- Prompts, commands and file contents are never stored or published.

## Download

**[Download ClawdStage for Windows](https://github.com/yilmaz-mert/clawdstage/releases/latest/download/clawdstage-x86_64-pc-windows-msvc.exe)** (64-bit), put it in a folder where it can stay, and start it. The first start asks whether it may add its hooks to Claude Code's settings. If you say no, it ends and changes nothing. After a yes there is no window, only Clawd's icon by the clock, perhaps behind the small arrow (^).

The program is not signed, so Windows may say "Windows protected your PC". If you got it from the link above, choose "More info", then "Run anyway". To make sure that the file is the published one, right-click an empty spot in its folder, choose "Open in Terminal" and run the line below. The result has to be the one in `SHA256SUMS.txt` on the [release page](https://github.com/yilmaz-mert/clawdstage/releases/latest); capital and small letters do not matter.

```powershell
Get-FileHash clawdstage-x86_64-pc-windows-msvc.exe
```

To update, quit ClawdStage from its menu and put the new file in the place of the old one, under the same name: "start with Windows" remembers both.

To remove it, switch off "start with Windows" in its menu, quit it there, then delete the file. Your settings, a backup of Claude Code's settings and the log stay in `%APPDATA%\ClawdStage` and `%LOCALAPPDATA%\ClawdStage`; delete these folders too if you do not want them.

## Use

A click on the icon opens the menu: settings, pause, start with Windows, quit.

The settings open in your browser, on a page that only this computer can reach. It shows the card as it is now, or an example of each activity, and lets you choose what is on it and which projects are never shown. It speaks English and Turkish. Under "Advanced" you can use a Discord application of your own, whose name then stands on the card instead of ClawdStage.

ClawdStage adds its hooks to Claude Code's `settings.json` while it runs and takes them out when it ends. If it was killed, start it again and quit it from its menu, or run `clawdstage-cli hooks uninstall`.

`clawdstage-cli` is the same for a terminal, with tools for testing. On the release page it is called `clawdstage-cli-x86_64-pc-windows-msvc.exe`. `clawdstage-cli managed` is for programs that run ClawdStage in the background, such as Vanta Deck: see [docs/managed-api.md](docs/managed-api.md). The log is `%LOCALAPPDATA%\ClawdStage\clawdstage.log`; the settings are kept in `%APPDATA%\ClawdStage\settings.json`.

## Build from source

You need Rust (the version in `rust-toolchain.toml` is picked up automatically) and Visual Studio Build Tools with the x64 C++ toolset.

```powershell
./scripts/cargo.ps1 test --workspace
./scripts/cargo.ps1 build --release
./target/release/clawdstage.exe
```

## Not affiliated

ClawdStage is an unofficial project. It is not made, endorsed or sponsored by Anthropic or Discord. "Claude" and "Claude Code" are trademarks of Anthropic and are used here only to say what the program works with. The pictures are unofficial fan art, drawn for this project: the character in them, Clawd, is Claude Code's mascot and belongs to Anthropic.

## Licence

[MIT](LICENSE) for the code. It does not cover the pictures of Clawd (`assets/`, the icons and the drawings in `tools/spritegen`): the character is not ours to license.

The programs contain open-source libraries. Their licences are in `THIRD-PARTY-LICENSES.txt` and `RUST-STANDARD-LIBRARY-LICENSES.html` with every release from v0.0.2 on.
