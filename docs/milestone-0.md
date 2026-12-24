# Milestone 0: what was measured

Measured on 2026-12-24 with Windows 11, Claude Code CLI 2.1.328 and the Discord desktop client.

## Experiment A: Discord card (`clawdstage probe --tour`)

| Question | Result |
|---|---|
| Does Discord accept external GIF addresses in both image slots? | Yes, for all six combinations of type and `status_display_type` |
| Does jsDelivr serve the tagged files unchanged? | Yes: `image/gif`, identical bytes |
| Do both images move? | Yes, both, seen on the desktop client. Phone: not checked |
| Playing or Watching as the default? | Playing, chosen by eye. Watching stays available as a setting, because Playing can hide a real game |
| How many text lines does the Playing card show? | Two (`details`, `state`). The large image's text did not appear as a third line |
| Does the member list show `state` or `details` instead of the name? | **open** |
| Does the timer disappear with `--no-timer`? | **open** |

## Experiment B: HTTP hooks

Headless sessions (`claude -p`) in throwaway folders with project-level hooks.

| Question | Result |
|---|---|
| Does a literal token in `headers` arrive? | CLI: yes, on every event. VS Code: **open** |
| Event order of a plain turn | `UserPromptSubmit`, then `PreToolUse` and `PostToolUse` per tool, `Stop`, `SessionEnd` |
| Is the connection reused? | Yes, one socket for the whole session |
| Cost of a closed port | Refused in 1–2 ms. No delay visible in 3 runs each without hooks, with the server up and with it down; the runs vary by about 1 s, so a smaller cost would not show |
| What does the user see when the server is down? | `PreToolUse`: "A hook gave no usable answer, so it didn't check this action." `Stop`: "stop hook reported a problem". `SessionEnd`: the refused connection on stderr. How this looks in the interactive terminal and in VS Code: **open** |
| Does `~/.claude/sessions/<pid>.json` follow the state? | `busy` and `idle`: yes, and the file goes away at the end. Waiting for a permission: **open** |
| Order of events for approve, deny, Esc and a closed window | **open** |

## Consequences so far

- Hooks must not stay installed while ClawdStage is not running: the messages are visible, and "didn't check this action" sounds alarming.
- The hook server has to keep connections open between requests.
