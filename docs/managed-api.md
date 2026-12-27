# Managed mode and the control API

How another program, such as Vanta Deck, runs ClawdStage in the background and talks to it.

## Ship

Every [release](https://github.com/yilmaz-mert/clawdstage/releases) holds the program and, in `SHA256SUMS.txt`, its checksum. If you pass the program on, pass on `THIRD-PARTY-LICENSES.txt` and `RUST-STANDARD-LIBRARY-LICENSES.html` from the same release (from v0.0.2 on) and ClawdStage's own [LICENSE](../LICENSE) with it.

From v0.0.5 on every release also holds `clawdstage.json`, which describes its files, and `clawdstage.json.sig`, a signature of it. Those of the newest release are always at

```text
https://github.com/yilmaz-mert/clawdstage/releases/latest/download/clawdstage.json
https://github.com/yilmaz-mert/clawdstage/releases/latest/download/clawdstage.json.sig
```

```json
{
  "contract": 1,
  "version": "0.0.5",
  "assets": "https://cdn.jsdelivr.net/gh/yilmaz-mert/clawdstage@assets-v0.2.0/assets/v1/",
  "program": {
    "name": "clawdstage-cli.exe",
    "url": "https://github.com/yilmaz-mert/clawdstage/releases/download/v0.0.5/clawdstage-cli-x86_64-pc-windows-msvc.exe",
    "sha256": "<64 lower-case hex digits>",
    "size": 3442688
  },
  "licences": [
    { "name": "THIRD-PARTY-LICENSES.txt", "url": "…/v0.0.5/THIRD-PARTY-LICENSES.txt", "sha256": "…", "size": 130618 },
    { "name": "RUST-STANDARD-LIBRARY-LICENSES.html", "url": "…/v0.0.5/RUST-STANDARD-LIBRARY-LICENSES.html", "sha256": "…", "size": 425651 }
  ]
}
```

- `contract` is the number of the way described in this document: the commands, the greeting, the end, the API. Now `contract` is 1. It goes up only with a change that breaks a program written for the number before; a new field or a new setting does not. Do not run a version with a number you do not know.
- `version` is always plain `x.y.z`, never a pre-release.
- `assets` is the folder of the card's pictures, with a slash at the end. Its tag is `assets-v` and a version, and the folder in it is `assets/v1/`.
- The names, and the order of the licences, do not change. Every `url` is in `releases/download/v<version>/` of this repository.
- `clawdstage.json` is smaller than 16 KiB, and each file smaller than 32 MiB.
- Ignore fields that you do not know.

Check the signature before you believe a word of the file, and the size and checksum of each file before you use it:

1. The public key is [release.pub](../release.pub). Build it into your program; do not download it.
2. Both it and the signature are in the form Tauri uses: the text of [minisign](https://jedisct1.github.io/minisign/), in base64 once more. Decode them, and any minisign library can verify `clawdstage.json` with them. The signature is one of the prehashed kind (`ED`).
3. The trusted comment of the signature names the file and the version it was made for (`file:clawdstage.json`, `version:0.0.5`).
4. An older release has a valid signature too: do not go back to a lower version because somebody offers it.

## Start

```text
clawdstage-cli-x86_64-pc-windows-msvc.exe managed [--install-hooks]
```

There is no icon and no message box, and "start with Windows" is never touched. The settings are the same as those of ClawdStage on its own, `%APPDATA%\ClawdStage\settings.json`.

Versions of different age may share that file:

- A setting that a version does not know (a name at the top level of the file) does not keep it from starting. It is left in the file with its value whenever ClawdStage saves, its name is logged once as a warning, and the API neither shows nor changes it.
- The exception is a name that differs from `stealth`, `showProject`, `showAgents`, `showVerb` or `showTimer` only by upper and lower case or by up to two letters. It is taken for a misspelling that would publish more than the user wants, and ClawdStage does not start.
- An unknown value of a known setting, such as `"language": "de"`, is an error too. So a new version must never add a value to an existing setting, only a setting with a new name.
- v0.0.3 and earlier do not start with a file that holds any setting they do not know.

| | |
|---|---|
| `--install-hooks` | The user has agreed, in your own window, that ClawdStage adds its hooks to Claude Code's settings while it runs. The consent is saved as `manageHooks`. |
| without it | A consent saved earlier counts. Without one ClawdStage runs, but hears nothing, looks at nothing and shows no card until `POST /api/hooks`. |

**stdin** has to be a pipe that you keep open and never write to. When it closes, ClawdStage ends. Windows closes it when your program ends or crashes, so nothing is left behind. Do not let other child processes inherit your end of it. With no stdin at all (`NUL`) ClawdStage ends at once.

**stdout** carries exactly one line, as soon as both servers can be reached and the hooks, if the user has agreed to them, are in place:

```json
{"apiPort":51234,"apiToken":"<64 hex digits>","hookPort":47650,"version":"0.0.1"}
```

Ignore fields that you do not know. The port and the token of the API are new at every start; keep the token in memory only. `hookPort` is for Claude Code, not for you.

**stderr** is the log. It holds no prompts, commands or tokens. Keep reading it, close it, or send it to `NUL`: a pipe that is open and full would stop ClawdStage. `RUST_LOG` has no effect in managed mode.

If stdout ends without a line, the start has failed: the exit code is 1 and the last line on stderr says why. The usual reasons are that ClawdStage is running already (`port 47650 is taken`), that the Claude Code for the terminal is too old, or that a settings file is not valid.

## End

Either way takes the hooks out of `~/.claude/settings.json`, leaves everything else in it as it was, and closes the connection to Discord, which takes the card down:

- `POST /api/shutdown`
- closing stdin

The process then ends by itself within about two seconds, with exit code 0. Allow it up to five: Claude Code's settings may be busy for a moment. Exit code 1 means that something went wrong on the way; stderr says what, also if the hooks could not be removed.

Do not kill the process, and do not put it into a job object that does: the hooks would stay, and Claude Code would show an error for each of them. If it has happened, the next start with consent followed by a normal end cleans up, and so does `hooks uninstall` below.

## Requests

HTTP/1.1 to `http://127.0.0.1:<apiPort>`, with

```text
Authorization: Bearer <apiToken>
```

`Host` has to be exactly `127.0.0.1:<apiPort>`. A request with a foreign `Origin` is refused, so send them from your backend, not from a web view. Bodies are JSON, up to 64 KiB.

| Status | |
|---|---|
| 200 | Done. |
| 400 | Not done. `{"error": "<English sentence>", "code": "nothingToHide" \| "badApplicationId" \| "badButton" \| null}`. The sentence can quote the name of a project, so do not log it. |
| 401, 403 | Wrong token; wrong `Host` or `Origin`. |

### `GET /api/state`

Cheap enough to ask once a second while somebody is looking.

```json
{
  "version": "0.0.1",
  "settings": { "showProject": true, "stealth": ["client"], "port": 47650, "manageHooks": true },
  "paused": false,
  "autostart": null,
  "hooksInstalled": true,
  "delivery": "done",
  "live": { "type": 0, "details": "Combing… ✻", "state": "my-project" },
  "projects": [{ "path": "C:\\Projects\\my-project", "name": "my-project", "hidden": false }],
  "projectPage": null,
  "problems": []
}
```

(`settings` and `live` are shortened here.)

- `live`: the card as it is sent to Discord, in Discord's own field names, or `null`. `buttons`, a list of `{"label", "url"}`, is there only if there are any: two at most, in the order ClawdStage, project, the user's own. The one of the project can come a few seconds after the card. If Discord refuses a card, it is tried again without its buttons and then without its picture too, and buttons that were refused are left off the next cards; `live` and `delivery` do not tell.
- `delivery`: what became of it.
  - `offline`: Discord does not answer, or there has been no card yet.
  - `unknownApplication`: Discord does not accept `discordClientId`.
  - `onItsWay`: Discord still shows the card before. This can take up to 20 seconds.
  - `done`: Discord shows `live`.
  - `refused`: Discord did not accept this card and shows none.
- `projects`: the ones seen since the start, or since the consent was given if that was later. For the user's own eyes; do not store or send them.
- `projectPage`: what ClawdStage knows about the public GitHub page of the project on the card: `asking`, `public`, `none` (none was found that everybody can open, or it belongs to a hidden project) or `unknown` (GitHub did not answer or refused to; it is asked again after five minutes). `null` while no such page is wanted: `projectButton` is off, there is no card, or the project's name is not on it. v0.0.5 and earlier do not send it.
- `problems`: what in Claude Code's settings keeps the hooks from working: `allHooksOff`, `addressNotAllowed`, `unreadable`.
- `autostart`: always `null` in managed mode.

### `POST /api/change`

Every field is optional. A request that is refused with 400 changes nothing.

```json
{
  "paused": true,
  "settings": { "showFile": true, "discordClientId": "1234567890123456789" },
  "hide": "C:\\Projects\\client",
  "unhide": "other"
}
```

- `paused`: takes the card down at once, for example when a game starts, and brings it back. It is not saved: ClawdStage always starts unpaused.
- `settings`: only the given ones change. They are saved and take effect at once.

  | Name | Value | Default |
  |---|---|---|
  | `showProject`, `showAgents`, `showVerb`, `showTimer` | boolean | `true` |
  | `showFolder`, `showFile` | boolean | `false` |
  | `activityType` | `"playing"`, `"watching"` | `"playing"` |
  | `reportSeconds` | whole number | `20` |
  | `hideIdleMinutes` | whole number: how long an idle card stays; `0` is until Claude Code closes | `0` |
  | `language` | `"en"`, `"tr"`, `null` for the browser's | `null` |
  | `discordClientId` | 17 to 20 digits, `null` or `""` for ClawdStage's own | `null` |
  | `clawdstageButton` | boolean: a button on the card that leads to ClawdStage on GitHub | `false` |
  | `projectButton` | boolean: a button with the name of the shown project that leads to it on GitHub, if everybody can open that page | `false` |
  | `customButton` | boolean: a button of the user's own, which needs the next two | `false` |
  | `customButtonLabel` | text of 2 to 32 UTF-16 units, `null` or `""` for none | `null` |
  | `customButtonUrl` | complete `https://` address, `null` or `""` for none | `null` |

  `language`, `discordClientId`, `customButtonLabel` and `customButtonUrl` are left out of `GET /api/state` while they are `null`, `hideIdleMinutes` while it is `0`, and the three buttons while they are `false`. v0.0.3 and earlier do not know `hideIdleMinutes` and the five for the buttons: once one of them is saved with another value, they do not start.

  An address for a button has at most 512 bytes and only the characters of RFC 3986, so others have to be encoded (`xn--…`, `%C3%A7`), and holds no user name or password: the card is public. A label or address that is not good is refused with `badButton`, also while the button is off, and so is `customButton` without both of them. v0.0.5 and earlier know none of the five and show no buttons.

  With `projectButton` on, ClawdStage looks for the remote `origin` in the Git settings of the project and asks `api.github.com`, without any account, whether that repository is public. It is all that ClawdStage itself asks the internet, and it never asks about a project that is hidden or whose name is not on the card. A repository counts as hidden, wherever it is worked on, if its Git settings lie in a hidden folder, if an entry of `stealth` is the full path of a clone or working copy with the same address on GitHub, or if a hidden bare name is in its address. Another clone is not recognised if only a folder above the hidden one is an entry, or if its `origin` is written with an SSH alias or an old name of the repository.

  `port`, `manageHooks` and `stealth` are not changed here.
- `hide`: a full path hides everything below it, a bare name every folder called so. `unhide` takes an entry exactly as it stands in `settings.stealth`.

### `POST /api/hooks`

- `{"installed": true}`: the user has agreed. Adds the hooks now and at every later start, and finds the sessions that are open already. It asks Claude Code for its version first, so it can take a few seconds.
- `{"installed": false}`: takes the consent back, and then the hooks out. The card goes at once, and everything known about sessions and `projects` is forgotten. The answer is 400 if one of the two settings files cannot be changed at that moment. The card and the consent are gone all the same, but repeat the request:
  - `hooksInstalled` is still `true`: the hooks could not be taken out. ClawdStage also tries it again when it ends, and at the next start without consent.
  - Otherwise the consent could not be deleted from ClawdStage's own file, and would count again at the next start.

v0.0.4 went on showing open sessions without consent.

### `POST /api/shutdown`

No body. Answers 200 and then ends as described above.

### The settings page

`http://127.0.0.1:<apiPort>/#<apiToken>`, opened in the user's browser, is ClawdStage's own settings page.

## Uninstall

1. If it is running: `POST /api/hooks` with `{"installed": false}`, then `POST /api/shutdown`, and wait for the process to end.
2. If it is not: run `clawdstage-cli … hooks uninstall` and wait for exit code 0. It takes out hooks that a killed process has left and takes the consent back. It also switches off "start with Windows" of a ClawdStage that the user has installed separately, because without consent that one could only ask again.
3. Delete the program and, if the user wants their settings gone, `%APPDATA%\ClawdStage`.
