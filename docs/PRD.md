# Agent Space: product requirements

Working title. Draft 5, 28 December 2026. Based on an interview with Kaushik and feedback on earlier drafts.

**Changed in draft 5:** pixel art is the first theme, and the office has rooms instead of only cubicles. The build is described in [IMPLEMENTATION.md](IMPLEMENTATION.md).

## In one paragraph

Agent Space is a Mac app that turns your Claude Code and Codex sessions into a small animated office. Each project has its own studio, and each desk is one session, with its agent and any helpers around it. You can see who is working, hover to peek at a terminal, and click to use it. When an agent needs permission or an answer, it stands up and raises its hand, your Mac notifies you, and you reply right there.

## The problem

With several sessions open:

1. An agent stops to ask something and waits until you happen to check its terminal.
2. You forget which session is doing what.
3. You keep switching between terminals to find out and reply.

**Who it's for:** you first. Later, other developers who run several coding agents on a Mac.

**What should make it worth using**

Office-style agent viewers already exist, and so do full agent managers. We found none that clearly combines all of these, based on reading what they offer:

1. A real Mac app that is light enough to leave open all day.
2. The real Claude Code and Codex terminals, not a separate chat that replaces them.
3. Approving the exact request from the office, for both agents.
4. A calm scene where the only loud thing is an agent that needs you.

If a feature doesn't support one of these four, it can wait.

**Success means**

- You notice and answer a waiting agent without hunting for its terminal.
- You start new sessions in the office by choice.
- You still have it open after two weeks of normal work.

## What you decided

| Topic | Decision |
|---|---|
| Look | A pixel-art office with rooms, a bit gamified, in our own style. Matte comes later |
| Themes | Supported from the start. Six to choose from: Garden, Christmas, Halloween, Diwali, Blossom and Beach |
| Sessions | Start them in the office for full control |
| Desk | One desk is one session, in its project's studio |
| Raises a hand | Needs permission, or asked a question |
| Alert | A Mac notification, no sound |
| Response | Reply inside the app |
| Terminal | Hover to peek, click to see and use it |
| Input | Typing and an OK button for now |
| Helpers | Shown as small robots near the desk, labelled with their task. The open session and the hover view show what each one is doing |
| Closed session | The agent leaves and the desk becomes free |
| Usage | Visible all day, smooth and light on memory |
| Form | A Mac app, not a website |
| Agents | Claude Code and Codex side by side, with room for more |
| Audience | You first, then open source |

## How it behaves

### Two kinds of session

This is the most important design choice.

| | Started in the office | Started in Terminal |
|---|---|---|
| Appears in a desk | Yes | Claude Code: yes. Codex: only after you bring it in |
| Shows state and raises a hand | Yes | Claude Code only |
| Full live terminal in the app | Yes | No, only its latest activity |
| Notification when it needs you | Yes | No |
| Type and approve in the app | Yes | Only after you move it in |

When the app starts a session, it owns that terminal and can show and control everything. A session started in Terminal belongs to Terminal. To bring one in, it is closed there, with your permission, and the same conversation resumes in a desk.

### Agent states

| State | What you see | Alert |
|---|---|---|
| Working | Typing at the desk, code moving on the screen | No |
| Needs permission or an answer | Stands up, turns to you and raises a hand. Red screen and sign | Yes |
| Finished | Stops typing and leans back, "Ready to review" | No |
| Failed | Slumped at the desk, with the reason | No |
| Starting | Walks in and sits down | No |
| Closed | Walks out, desk becomes free | No |

### Requirements for version one

1. **Start a session** by clicking an empty desk, choosing Claude Code or Codex, a project folder and the task.
2. **Bring chats in.** Past Claude Code and Codex chats can be found in the library and continued in a desk. Claude sessions still running in Terminal also appear automatically, and an idle one can be moved in.
3. **Peek on hover.** The last few terminal lines appear beside the pointer.
4. **Use the terminal on click.** The view moves to that desk and opens the real terminal beside it. Anything that works in Terminal works here.
5. **Answer quickly.** A waiting agent shows what it needs, with an OK button and a text box.
6. **Raise and lower hands correctly**, including when you answer from the terminal.
7. **Notify once per request.** Clicking the notification opens that desk.
8. **Show the essentials:** session name, project, your latest request, current step and time in that state.
9. **Session bar.** Every session has a numbered slot, so a number key takes you to it.
10. **Close safely.** Agents keep working when the window closes. Stopping them is a separate, clear action. After a restart of the Mac, the app offers to bring back what was open.
11. **All day.** A menu bar item that shows who needs you and answers short requests, "keep on top" for the window, and a switch that hides names and text while screen sharing.
12. **Clean install and removal.** The app never changes your Claude Code or Codex settings. One menu item removes it with all its files, and leaves your chats.

### The game feel

In version one, all of it carries information: agents walk in and out, sit, type, stand and wave, and helpers are small robots. Later: decorate desks, choose outfits, day and night, a bigger office as you add projects. No points or streaks unless you want them.

### Not in version one

- Voice. Typing comes first, and speech can feed the same text box later
- Typing into sessions that belong to Terminal
- Agents other than Claude Code and Codex, cloud sessions, other computers, Windows and Linux
- Moving one chat between Claude Code and Codex
- Live state for Codex sessions running outside the office
- Agents talking to each other

## The look

The sketch is `sketches/rooms.html`. Earlier ideas are in `sketches/office.html` and `sketches/index.html`.

### Every room has a job

Where an agent stands tells you its state, even from across the room.

| Room | Who is there | Click it to |
|---|---|---|
| Project studio, one per project | Agents that are working or need you | Open an agent |
| Review room | Agents that finished and wait for your review | Open the result |
| Kitchen | Agents with nothing to do | Give one a new task |
| Library | Past chats, as books | Bring a chat back |
| Front door | New agents arriving | Start a session |

An agent that needs you stays at its desk, turns red and raises its hand. It never waits in a side room where you could miss it.

### Our style

- An angled, cutaway view of one floor, like a small model on your desk.
- Light, warm colours with dark outlines, and a night version with glowing screens. It follows the Mac's setting, or stays light or dark if you choose that. Each project has its own floor and clothing colour.
- The building stands in a quiet garden. It is only decoration, so it stays sparse and never competes with the agents.
- Round-headed characters with simple faces.
- Red is used only for "needs you".
- Pixel lettering for titles, buttons and room names. Names, messages and terminals use normal fonts.
- All characters, furniture and layouts are drawn by us. We don't copy another app's artwork or screens.
- The camera angle is fixed. You can zoom and move around, but not rotate.
- Movement respects the Mac's Reduce Motion setting.

### How themes work

A theme is a pack of images plus a small file that says where each one goes. It changes the garden, the plants and decorations, the lights on the walls and what people wear. The rooms, everyone's place, the interface colours, terminals, replies and alerts are the same in every theme. Red clothes and red screens always mean that an agent needs you, so no theme uses red for anything large.

You choose the theme next to the light and dark button. It changes at once and is remembered. Every theme has a light and a dark version.

Themes are modelled in 3D, then saved as images while building the app. The app only shows images, so no 3D engine runs all day. Only the active theme is loaded, so a theme costs no extra memory.

Each theme has something small in the air over the garden: snow, falling leaves, sparks, petals, sand in the wind, or fireflies. It moves slowly, about one pixel at a time, and never over a room or an agent. It pauses beside an open session, and in an unused window while nobody works. Reduce Motion turns it off.

Possible later themes: matte model office, blocky office, space station. These change the building itself, so they need more than a new pack of decorations.

## Technology

**Tauri is a Rust framework.** Choosing it is choosing Rust.

| Part | Built with |
|---|---|
| Keeping terminals running in the background | Our own small Rust engine |
| Tracking sessions, approvals, notifications, files | Rust |
| Office scene | TypeScript on a 2D canvas, using pre-drawn theme images |
| Making theme images | Three.js, used only while building |
| Terminal display | xterm.js, the terminal used by VS Code |
| Panels and text boxes | React and TypeScript |

**Why not everything in Rust?** A Rust game engine such as Bevy could draw the office. We would then have to build the terminal display, text selection, copy and paste, and text boxes ourselves. That is a lot of work for little gain, because the scene is small.

**Why not Go?** Wails is the Go equivalent and would work. It draws the interface the same way, so the UI would not be faster. Rust has no garbage collector and Tauri has the stronger desktop features.

How each agent is started, watched, answered and resumed is in [IMPLEMENTATION.md](IMPLEMENTATION.md), with what has been tested.

### Safety and privacy

- The app sends an approval only when you press OK or type it. Nothing is approved automatically.
- OK always shows the exact command or file it applies to.
- The app itself sends nothing over the internet. Claude Code and Codex connect as they normally do.
- The local address accepts only this Mac and requires a secret token, because the app can now control agents.
- Terminal text stays in memory and isn't written to logs.
- If the app isn't running, sessions in Terminal carry on as normal.

### Performance targets

Proposed limits to test against, not measurements.

| Measure | Target |
|---|---|
| App memory, including the web engine | Under 250 MB with six desks |
| CPU while visible and calm | Under 5% of one core |
| CPU when hidden or covered | Close to 0%, scene paused |
| Key press to letter on screen | Feels the same as Terminal |

The agents are the larger cost. The two Claude Code sessions measured on this Mac used 259 MB and 333 MB each. That is the same wherever they run, and no choice of language for this app changes it. In short tests, Codex used 85 to 135 MB per terminal plus about 230 MB once for its shared server.

## Risks to settle first

1. **The background engine.** It must keep agents running and redraw their terminals exactly, so step 1 must prove it before anything is built on top.
2. **The OK button.** It must answer the exact request on screen, never a newer one.
3. **Questions written as plain text** at the end of a turn are reported as finished, not as a question. They show as "Ready to review" with no alert.
4. **Scene left open all day.** Redraw only what moves, at about 12 frames a second for typing, and stop when hidden. Only the open desk keeps a fully rendered terminal.
5. **Clicking a notification** may need a small native macOS piece.
6. **Claude Code and Codex updates** can change how we connect, so each has its own module and repeatable checks.

## Build order

1. One real Claude session in the app
2. Raised hands, OK and notifications
3. Codex and many sessions together
4. The pixel office
5. Bringing chats in and restoring them
6. All-day use, then two weeks of real work

Each step and its pass condition is in [IMPLEMENTATION.md](IMPLEMENTATION.md).

### Version one is done when

- A full working day can be done from the office without opening Terminal.
- Every permission request and `AskUserQuestion` prompt or Codex equivalent raises a hand, and every hand comes down after an answer.
- OK never approves anything other than the request shown.
- Sessions started in Terminal appear and are never slowed or changed.
- All performance targets are met.

## Open decisions

1. Should a plain-text question at the end of a turn also raise a hand, accepting some false alarms?
2. The name.
