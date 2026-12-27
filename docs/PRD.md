# Agent Space: product requirements

Working title. Draft 3, 27 December 2026. Based on an interview with Kaushik and feedback on earlier drafts.

**Changed in draft 3:** the app supports themes, version one ships with the matte model office, and the scene uses pre-drawn images to keep memory and CPU low.

## In one paragraph

Agent Space is a Mac app that turns your Claude Code sessions into a small animated office. Each cubicle is one session, with its agent at the desk and any helpers around it. You can see who is working, hover to peek at a terminal, and click to use it. When an agent needs permission or an answer, it stands up and raises its hand, your Mac notifies you, and you reply right there.

## The problem

With several sessions open:

1. An agent stops to ask something and waits until you happen to check its terminal.
2. You forget which session is doing what.
3. You keep switching between terminals to find out and reply.

**Who it's for:** you first. Later, other developers who run several Claude Code sessions on a Mac.

**Success means**

- You notice and answer a waiting agent without hunting for its terminal.
- You start new sessions in the office by choice.
- You still have it open after two weeks of normal work.

## What you decided

| Topic | Decision |
|---|---|
| Look | An office with cubicles, a bit gamified. Matte model theme first |
| Themes | Supported from the start, one shipped in version one |
| Sessions | Start them in the office for full control |
| Cubicle | One cubicle is one session, with one or more agents in it |
| Raises a hand | Needs permission, or asked a question |
| Alert | A Mac notification, no sound |
| Response | Reply inside the app |
| Terminal | Hover to peek, click to see and use it |
| Input | Typing and an OK button for now |
| Helpers | Shown as small companions in the same cubicle |
| Closed session | The agent leaves and the cubicle becomes free |
| Usage | Visible all day, smooth and light on memory |
| Form | A Mac app, not a website |
| Audience | You first, then open source |

## How it behaves

### Two kinds of session

This is the most important design choice.

| | Started in the office | Started in Terminal |
|---|---|---|
| Appears in a cubicle | Yes | Yes |
| Shows state and raises a hand | Yes | Yes |
| Full live terminal in the app | Yes | No, only its latest activity |
| Type and approve in the app | Yes | No, one click opens its Terminal tab |

When the app starts a session, it owns that terminal and can show and control everything. A session started in Terminal belongs to Terminal. To bring one in, you close it there and the app resumes the same conversation in a cubicle.

### Agent states

| State | What you see | Alert |
|---|---|---|
| Working | Typing at the desk, code moving on the screen | No |
| Needs permission or an answer | Stands up, turns to you and raises a hand. Red screen and sign | Yes |
| Finished | Stops typing and leans back, "Ready to review" | No |
| Failed | Slumped at the desk, with the reason | No |
| Starting | Walks in and sits down | No |
| Closed | Walks out, cubicle becomes free | No |

### Requirements for version one

1. **Start a session** by clicking an empty cubicle, choosing a project folder and typing the task.
2. **Find other sessions** already running in Terminal and give them cubicles automatically.
3. **Peek on hover.** The last few terminal lines appear beside the pointer.
4. **Use the terminal on click.** The view moves to that cubicle and opens the real terminal beside it. Anything that works in Terminal works here.
5. **Answer quickly.** A waiting agent shows what it needs, with an OK button and a text box.
6. **Raise and lower hands correctly**, including when you answer from the terminal.
7. **Notify once per request.** Clicking the notification opens that cubicle.
8. **Show the essentials:** session name, project, your latest request, current step and time in that state.
9. **Session bar.** Every session has a numbered slot, so a number key takes you to it.
10. **Close safely.** Quitting the app warns you when agents are still working.
11. **All-day window.** Resizable, with "keep on top" and a switch that hides text while screen sharing.
12. **Clean install and removal.** The app shows any change to your Claude Code settings first, and can undo it.

### The game feel

In version one, all of it carries information: agents walk in and out, sit, type, stand and wave, and helpers are small robots. Later: decorate cubicles, choose outfits, day and night, a bigger office as you add projects. No points or streaks unless you want them.

### Not in version one

- Voice. Typing comes first, and speech can feed the same text box later
- Typing into sessions that belong to Terminal
- Other AI tools, cloud sessions, other computers, Windows and Linux
- Agents talking to each other

## The look

The sketch is `sketches/office.html`, with a switch between the matte and blocky themes. The first three ideas are in `sketches/index.html`.

- **Matte model office:** soft shapes, pale materials and calm colours, like an architect's model.
- Red is used only for "needs you".
- The camera angle is fixed. You can zoom and move around, but not rotate.
- All art is original. A blocky theme must not use Minecraft textures, characters, fonts or name.
- Movement respects the Mac's Reduce Motion setting.

### How themes work

A theme is a pack of images plus a small settings file with colours, fonts and positions. It covers the room, a cubicle, the agent in every state, the helper robot and the interface colours. Layout, terminals, replies and alerts are the same in every theme.

Themes are modelled in 3D, then saved as images while building the app. The app only shows images, so no 3D engine runs all day. Only the active theme is loaded.

Possible later themes: blocky office, pixel-art office, space station.

## Technology

**Tauri is a Rust framework.** Choosing it is choosing Rust.

| Part | Built with |
|---|---|
| Running terminals, tracking sessions, notifications, files | Rust |
| Office scene | TypeScript on a 2D canvas, using pre-drawn theme images |
| Making theme images | Three.js, used only while building |
| Terminal display | xterm.js, the terminal used by VS Code |
| Panels and text boxes | React and TypeScript |

**Why not everything in Rust?** A Rust game engine such as Bevy could draw the office. We would then have to build the terminal display, text selection, copy and paste, and text boxes ourselves. That is a lot of work for little gain, because the scene is small.

**Why not Go?** Wails is the Go equivalent and would work. It draws the interface the same way, so the UI would not be faster. Rust has no garbage collector and Tauri has the stronger desktop features.

### How it knows what's happening

| Need | Source | Confidence |
|---|---|---|
| Show and type into a session | Rust starts `claude` in a terminal it owns | Tested with a small script: the screen can be read and it responds to keys |
| Needs permission | `PermissionRequest` hook | Documented, fires immediately |
| Asked a question | `PreToolUse` hook for `AskUserQuestion` | Documented |
| Latest request, current step | `UserPromptSubmit` and `PreToolUse` hooks | Documented |
| Helpers | `SubagentStart` and `SubagentStop` hooks | Documented |
| Finished, failed, closed | `Stop`, `StopFailure` and `SessionEnd` hooks | Documented |
| Sessions in Terminal | `~/.claude/sessions/*.json` | Seen on this Mac. Undocumented, so it may change |
| Open a Terminal tab | AppleScript, matched by terminal ID | Terminal lists the needed controls. Untested |

Hooks are small calls Claude Code can make to a local address when something happens.

### Safety and privacy

- The app sends an approval only when you press OK or type it. Nothing is approved automatically.
- OK always shows the exact command or file it applies to.
- The app itself sends nothing over the internet. Claude Code connects as it normally does.
- The local address accepts only this Mac and requires a secret token, because the app can now control agents.
- Terminal text stays in memory and isn't written to logs.
- If the app isn't running, sessions in Terminal carry on as normal.

### Performance targets

Proposed limits to test against, not measurements.

| Measure | Target |
|---|---|
| App memory, including the web engine | Under 250 MB with six cubicles |
| CPU while visible and calm | Under 5% of one core |
| CPU when hidden or covered | Close to 0%, scene paused |
| Key press to letter on screen | Feels the same as Terminal |

The agents are the larger cost. The two Claude Code sessions measured on this Mac used 259 MB and 333 MB each. That is the same wherever they run, and no choice of language for this app changes it.

## Risks to settle first

1. **Quitting or crashing the app stops the sessions it owns.** The conversation is saved and can be resumed, but work in progress stops. A background helper could keep them alive later.
2. **The OK button.** It must answer the exact request on screen, never a newer one.
3. **Questions written as plain text** at the end of a turn are reported as finished, not as a question. They show as "Ready to review" with no alert.
4. **Scene left open all day.** Redraw only what moves, at about 12 frames a second for typing, and stop when hidden. Only the open cubicle keeps a fully rendered terminal.
5. **Clicking a notification** may need a small native macOS piece.
6. **Claude Code updates** can change undocumented files, so reading them lives in one tested module.

## Build order

1. **Prove it.** A plain Tauri window that starts two real sessions, shows their terminals, accepts typing, detects a raised hand, answers with OK and sends a clickable notification. Measure memory and CPU.
2. **The office.** The matte scene connected to those real sessions, with peek, click, states and helpers.
3. **Everyday use.** Sessions from Terminal, resuming, all-day window options, settings install and removal. Use it for two weeks.
4. **Open source.** README, demo mode, signed download, a second theme, decoration and voice.

Rust isn't installed on this Mac yet, so step 1 starts there.

### Version one is done when

- A full working day can be done from the office without opening Terminal.
- Every permission request and `AskUserQuestion` prompt raises a hand, and every hand comes down after an answer.
- OK never approves anything other than the request shown.
- Sessions started in Terminal appear and are never slowed or changed.
- All performance targets are met.

## Open decisions

1. Should a plain-text question at the end of a turn also raise a hand, accepting some false alarms?
2. The name.
