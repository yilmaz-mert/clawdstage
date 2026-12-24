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

Run in throwaway folders with project-level hooks; the user's own settings were not touched. Three clients:

- **headless**: `claude -p`, version 2.1.328
- **terminal**: the interactive CLI 2.1.358, driven through a pseudo console
- **VS Code engine**: the `claude.exe` inside the extension (2.1.358), driven over the same stream protocol the extension uses. The panel itself was not opened, so how it draws hook errors is not known

| Question | Result |
|---|---|
| Does a literal token in `headers` arrive? | Yes, on every event from all three |
| Is the connection reused? | Yes, one socket per session |
| Cost of a closed port | Refused in 1-2 ms. No delay visible in 3 headless runs each without hooks, with the server up and with it down; the runs vary by about 1 s, so a smaller cost would not show |
| What does the terminal show when the server is down? | `<event> hook failed` and `connect ECONNREFUSED ...` for **every** event: four times in a turn with one tool call, plus "stop hook problem" in the corner |

### Order of events (terminal and VS Code engine agree)

| Situation | Events | `~/.claude/sessions/<pid>.json` |
|---|---|---|
| Permission, approved | `PreToolUse`, `PermissionRequest`, then nothing until `PostToolUse` | `waiting` about 0.2 s after the request, `busy` within 0.2 s of the approval |
| Permission, denied | `PermissionRequest`, `Interrupt` (`reason: permission_denied`). No `Stop` | `idle` |
| Esc while writing or while a tool runs | `Interrupt` (`reason: stop`). No `PostToolUse`, no `Stop` | `idle` |
| Subagent in the background | `PreToolUse` Agent, `SubagentStart`, `PostToolUse` Agent, `Stop` **with a running `subagent` in `background_tasks`**, the agent's own tools with `agent_id`, `SubagentStop`, a `UserPromptSubmit` nobody typed, `Stop` with an empty list | `busy` throughout |
| Window closed | `SessionEnd` (`reason: other`) | file removed |
| Tool refused by a deny rule | `PreToolUse`, then only `PostToolBatch` | `busy` |
| `cd` in a command | `cwd` moves in every later event | `cwd` stays where the session started |
| Permission asked by a subagent | `PermissionRequest` with `agent_id` | `waiting`, then `busy` |

Also seen: a `SubagentStop` with an unknown `agent_id` and an empty `agent_type` after many turns. The session file carries `entrypoint`: `cli`, `claude-vscode` or `sdk-cli` (headless).

## Consequences

- Hooks are present in the user's settings only while ClawdStage runs: added on start, removed on exit.
- An approval is visible only in the session file, so the file ends the waiting state early. Its layout is undocumented: everything must still work without it.
- A `Stop` is the end of the work only when no subagent or workflow is still running.
- `SubagentStop` for an agent that never started is ignored.
- Headless sessions are recognised by `entrypoint` and left out of the card.
- The hook server keeps connections open between requests.

## Idle memory

Release build (`run --dry-run`, no Discord connection, no hook traffic): 0.9 MB private bytes, 7.4 MB working set, 0.13 s of CPU time after 10 minutes.
