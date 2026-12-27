# Agent Space: product requirements

Working title. Draft 1, 27 December 2026. Based on an interview with Kaushik.

## In one paragraph

Agent Space is a small Mac app that shows every Claude Code session running on your computer as an animated character in one 2D scene. You can see what each agent is doing and what you last asked it for. When one needs permission or an answer, it raises its hand and your Mac notifies you. One click takes you to the right terminal tab. It stays open all day, so it must be calm, fast and light on memory.

## The problem

With several sessions open, three things go wrong:

1. An agent stops to ask something and waits until you happen to check its terminal.
2. You forget which session is doing what, and what you last asked for.
3. You keep switching between terminals to find out.

**Who it's for:** you first. Later, other developers who run several Claude Code sessions on a Mac.

**What success looks like**

- You notice a waiting agent within seconds, without checking terminals.
- You can name what every running agent is doing by looking at the scene once.
- You still have it open after two weeks of normal work.

## What you decided

| Topic | Decision |
|---|---|
| Purpose | Catch waiting agents, keep track of work, and see everything in one place |
| Raises a hand | Needs permission, or asked a question |
| Does not raise a hand | Finished, idle or failed. These show as calmer states |
| Alert | A Mac notification, no sound |
| Response | See what it needs, then jump to its terminal. Replies are typed there |
| Shown without clicking | Latest request, current step, what it needs, project and time |
| Details | The latest request in full, not a history |
| Helper agents | Small companions around the main agent |
| Closed session | Plays a short exit, then leaves the scene |
| Usage | Visible all day |
| Audience | You first, then open source |
| Technology | Rust, not Electron. Smooth UI, high speed and low memory |

## How it behaves

### Agent states

| State | What you see | Alert |
|---|---|---|
| Working | Busy animation and the current step | No |
| Needs permission | Hand up in the accent colour, with the command or file it wants | Yes |
| Asked a question | Hand up in the accent colour, with the question | Yes |
| Finished | Relaxed pose, "ready to review" | No |
| Failed | Slumped pose with the reason, such as a usage limit | No |
| Closed | Leaves the scene | No |

### Requirements for version one

1. **Find sessions automatically.** Every running session appears, including those started before the app. Nothing to register by hand.
2. **Group by project.** Sessions in the same folder share one area, and each agent keeps its place while it runs.
3. **Raise and lower hands correctly.** The hand goes up when the agent is blocked and comes down as soon as you answer in the terminal.
4. **Notify once per request.** The banner has the agent's name and what it needs. There is no banner if you're already looking at that terminal tab.
5. **Jump to the terminal.** Clicking the notification, or "Go to terminal" on an agent, brings that exact tab to the front.
6. **Show details on click.** Full latest request, current state, project and time in that state.
7. **Show helpers** while they run.
8. **Fit an all-day window.** It can be resized small and has a "keep on top" switch. At small sizes, text shrinks to name and state.
9. **Hide text for screen sharing.** One switch hides requests and commands but keeps the characters.
10. **Clean install and removal.** The app shows the exact change to your Claude Code settings before making it, keeps your existing settings, and can undo it.

### Not in version one

- Answering, approving, starting or stopping agents from the app
- Other AI tools, cloud sessions or sessions on other computers
- Request history, AI-written summaries or usage statistics
- Windows and Linux
- iTerm and VS Code jumping. Their sessions still appear

## The look

Three animated sketches are in `sketches/index.html`: outer space, a model studio and an abstract map.

**Recommendation: the model studio.** A raised arm needs no explanation, every agent has a fixed desk so you learn where to look, and the matte style matches the direction you liked for your portfolio. The scene should be separate from the session logic, so another theme can be added later.

Rules for any theme:

- One accent colour, used only for "needs you".
- Calm, professional and modern. No cartoon colours or toy props.
- Movement always means something: working, waiting, arriving or leaving.
- It respects the Mac's Reduce Motion setting, and never relies on colour alone.

## How it would work

**Tauri 2**, a Rust framework for desktop apps, with a **React and TypeScript** interface.

- **Rust** finds sessions, receives events, sends notifications and opens terminal tabs.
- **TypeScript** draws the scene on a canvas inside the Mac's built-in web engine.
- **Why not Electron:** it ships a full copy of Chromium with each app, which works against the memory goal.
- **Why not Go:** Wails would also work. Rust avoids a garbage collector, and Tauri covers the tray, notifications and always-on-top windows.

### Where the information comes from

Claude Code can call a local address when something happens. These calls are named hooks.

| Need | Source | Confidence |
|---|---|---|
| Running sessions, names, folders | `~/.claude/sessions/*.json` | Seen on this Mac. Undocumented, so it may change |
| Needs permission | `PermissionRequest` hook | Documented, fires immediately |
| Asked a question | `PreToolUse` hook for `AskUserQuestion`, which includes the question | Documented |
| Latest request | `UserPromptSubmit` hook. For sessions already running, the `last-prompt` entry in the transcript | Hook documented. Transcript format undocumented |
| Current step | `PreToolUse` hook | Documented |
| Helpers | `SubagentStart` and `SubagentStop` hooks | Documented |
| Finished or failed | `Stop` and `StopFailure` hooks | Documented |
| Closed | `SessionEnd` hook, plus checking that the process still exists | Documented |
| Terminal tab | Session process → its terminal ID → AppleScript selects that tab | Terminal lists the needed controls. The jump itself is untested |

### Safety and privacy

- Nothing leaves the Mac. No account, analytics or network calls.
- The app only observes. It never sends an approve or deny decision to Claude Code.
- If the app is closed, agents carry on. A failed call to a local address doesn't block them.
- Calls use a short timeout, because the default is 10 minutes and a frozen app could otherwise hold up an agent.
- The local address accepts connections only from this Mac and requires a secret token.
- Prompts and commands stay in memory and are not saved to disk or logs.
- It never opens the `.key` files stored beside the session files.

### Performance targets

These are proposed limits to test against, not measurements.

| Measure | Target |
|---|---|
| Memory, including the web engine | Under 150 MB |
| CPU with five agents on screen | Under 5% of one core |
| CPU when hidden or covered | Close to 0%, animation paused |
| Event to raised hand | Under half a second |
| Frame rate | Up to 60 while things move, lower when calm |

## Risks to settle first

1. **Questions written as plain text.** Agents often end a turn with an ordinary sentence such as "Should I continue?". Claude Code reports that as finished, not as a question. Version one would show the agent as finished with its last line visible, and no alert.
2. **Clicking a notification.** Tauri's standard notification support may not report clicks on a Mac. If so, a small native macOS piece is needed.
3. **Hands left up.** Denying or interrupting a request may not send a clear "answered" event. Any later activity from that session should lower the hand.
4. **Sessions already open during install.** They normally pick up settings changes, but some may need a restart.
5. **Mac permissions.** macOS will ask you to allow notifications and control of Terminal.
6. **Claude Code updates.** Undocumented files can change, so reading them must live in one small, tested module.

## Build order

1. **Prove the risky parts.** A bare app that lists real sessions, detects both kinds of raised hand, sends a clickable notification and jumps to the tab. Measure memory. Stop and rethink if any of these fail.
2. **Live scene.** The chosen look, connected to real sessions, with all states, helpers and details.
3. **Ready for all day.** Small size, keep on top, screen-sharing switch, settings install and removal, performance targets met. Then use it for two weeks.
4. **Open source.** README, demo mode with sample agents, signed download, iTerm and VS Code jumping.

Rust isn't installed on this Mac yet, so step 1 starts with that.

### Version one is done when

- Five sessions across at least two projects show the correct state through a normal working day.
- Every permission request and `AskUserQuestion` prompt raises a hand, and every hand comes down after an answer.
- Clicking a notification opens the correct tab every time in Apple Terminal.
- Closing or crashing the app never delays or changes an agent.
- All performance targets are met.

## Assumptions to confirm

These weren't covered in the interview:

- Claude Code only for version one. It's the only agent tool I found in use on this Mac.
- Personal and work sessions both appear. A folder filter could come later.
- About 2 to 10 agents at once. You used up to 8 sessions in a day in the past week.

## Open decisions

1. Which look: outer space, model studio or abstract map?
2. Should a plain-text question at the end of a turn also raise a hand, accepting some false alarms?
3. The name.
