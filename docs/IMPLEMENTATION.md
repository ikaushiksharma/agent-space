# Agent Space: implementation plan

27 December 2026. Goes with [PRD.md](PRD.md). Items marked **tested** were run on this Mac with Claude Code 2.1.358 and Codex 0.177.4. The scripts are in `probes/`.

## Short answers

| Question | Answer |
|---|---|
| Is it really Claude Code and Codex? | Yes. The app starts the `claude` and `codex` programs already installed, with your own sign-in, settings, skills and project instructions. It doesn't imitate them or handle your passwords |
| Can both run at once? | Yes. Each desk runs one or the other, side by side |
| How do I send a message? | Type in the real terminal, or use the quick reply box |
| Can I bring in an existing chat? | Yes, with the same agent. Its history comes along |
| Can a Claude chat continue in Codex? | Not directly, because they store chats differently. A written handover works and is planned for later |
| Can it control the Claude or Codex desktop apps? | No. It can continue some of those chats in a desk, but not drive those apps |

## How the parts fit

```
 Office window (TypeScript)
   scene · terminal · quick reply · session bar
        │  commands and events
 App (Rust)
   notifications · window · connection to the engine
        │  private socket
 Engine (our own, in Rust, runs in the background)
   session list · states · open requests · terminals
        │  one shared set of events
   ┌────┴──────────────┐
 Claude adapter      Codex adapter
   local event calls   control connection to one Codex server
```

States and open requests live in the engine, not in the app. A hand raised while the window is closed is still up when you open it.

The scene never knows which agent it is showing. Each adapter turns its agent's signals into the same few events: started, working on, needs permission, asked a question, finished, failed, helper started, helper ended, closed. Supporting another agent later means writing one more adapter.

## Our terminal engine

A small Rust program that runs separately from the window, so agents keep working when the window closes or the app updates. We write it ourselves, for this app only.

**What it does**

1. Starts `claude` or `codex` in a terminal it owns, and handles typing and resizing.
2. Remembers the last 1 MB of each terminal's output and replays it, so a reopened window shows the right thing at once.
3. Sends live output only for the desk that is open, and short text for hover.
4. Holds a quick reply while you have a half-typed message.
5. Follows what each agent is doing, and holds its requests until you answer.
6. Accepts connections only from your user account, through a private socket file.
7. Stops when no sessions are left and the app has quit.

**What it leaves out:** networking, other computers, split panes and its own command-line interface. Leaving these out keeps it small, light and easier to test.

**If it crashes,** the agents stop too. Chats are saved by Claude Code and Codex, so the app offers to resume them.

**Design rules for the engine**

- It runs from its own copy outside the app, started by macOS itself. As the app's child, everything its agents open would count as opened by the app, so quitting or updating the app could cost them their permission to open protected folders. The copy is only replaced while no engine runs. A test copy of the app, with `AGENT_SPACE_FOLDER` set, starts its engine directly.
- It holds a lock for as long as it runs, and only the lock's holder may replace the connection file. Getting this wrong leaves terminals that accept typing but do nothing.
- "Can't tell" is never treated as "stopped". The app waits and checks again.
- One place handles reconnecting, so the window never opens competing connections.

### Rules for using other projects

- Other open-source projects are for learning: how they behave, which problems they met, and which approach worked.
- We design and write our own code. We don't copy their files or rewrite them line by line.
- We draw our own characters, furniture and themes. We don't use another project's artwork.
- Libraries we depend on are listed in a standard third-party licences file, as in most apps.

## Design rules for the app

**Agents**

- Each adapter lists what its agent can do, such as "can approve in the app" or "has helpers". The interface reads that list and never checks for a name like "Claude" or "Codex".
- A helper's start only tells its kind, such as "fork". Its task comes from the call that asked for it, so the engine matches the two. Helpers of the same kind are matched in the order they were asked for.
- A helper has its own current step, so it never replaces what the main agent is doing.
- When a helper needs permission, its main agent's desk raises the hand and shows the helper's name.
- Event settings are added per session at start. We don't edit your global settings for office sessions.

**The office**

- Agents in the same project share a colour, so you can see who works together.
- The desk screen changes with the kind of work: editing, running a command, reading or searching.
- Finished agents go to the review room and idle ones to the kitchen, so a busy office and a quiet one look different from across the room.
- Red stays reserved for "needs you".
- Later: a small meter for how full an agent's memory is, moving furniture, and dressing your agents.

**Speed**

- Every build step records memory, CPU and frame rate, and compares them with the step before.
- The window receives only what it shows. Hidden terminals send a short summary, not their full output.
- No constant CSS animations. They keep the graphics chip busy even when nothing changes.

**What we leave out on purpose:** coins, levels, a shop, music and integrations. They add weight without helping you notice a waiting agent.

## How each job works

| Job | Claude Code | Codex |
|---|---|---|
| Start | Run `claude` in a hosted terminal, with an ID the app chooses. **Tested** | Run `codex` in a hosted terminal, connected to one Codex server the app starts. **Tested** |
| Know its state | Claude Code calls a private local address on each event. **Tested** | The Codex server sends live events, including "waiting on approval". **Tested** |
| Send a message | Typed into its terminal, then Enter. **Tested** | Typed into its terminal **(tested)**, or sent as a message to the server **(tested)** |
| OK button | The app replies to that exact request. **Tested** | The app replies to that exact request. **Tested** |
| Answer in the terminal instead | Works even while the app is waiting. **Tested** | Works, and the app is told it was answered. **Tested** |
| Question with choices | Detected with its text and choices. **Tested**. Answered in the terminal at first | Has its own request type. Untested |
| Continue an old chat | `claude --resume` with its ID. **Tested** | Resume by its ID. **Tested** |
| Helpers | Start and stop events. Documented | Each helper is its own thread. Untested |

**Nothing changes in your settings for office sessions.** Claude Code accepts the event settings when it starts, for that session only. Codex needs none.

### How a Claude hand goes up and down

Checked with real sessions by `probes/raised_hands.py`. `probes/claude_signals.py` shows the raw events.

| What happens | How the app knows |
|---|---|
| Claude asks | It calls us, and we hold that call open until someone answers |
| You click Allow or Deny | We reply to that exact call |
| You say yes in the terminal | Its title changes from `✳` to a spinner. No event comes until the command ends |
| You say no or press Esc | Claude drops the call |
| A helper asks | We are called, but the terminal shows nothing while we hold the call. "Answer in terminal" releases it |
| The terminal asks without calling us, such as for network access | A notification event, after about six seconds |

- Pressing Enter in the terminal is never taken as an answer, because it isn't always one.
- Allow and Deny wait a moment when a new request appears, so a double click can't approve the next one.
- Characters that could hide part of a command are shown as codes.

### How Codex is followed

```
codex terminal ── relay (one per session, in the engine) ── one Codex server
```

The relay passes everything on unchanged and reads along. Allow and Deny are sent on the terminal's own connection, and its prompt then closes by itself. `probes/codex_relay.py` shows the messages.

- Codex says when a request was answered, in the app or in the terminal, so the hand comes down at once.
- Allow is only offered when we can show exactly what it allows. Everything else is answered in the terminal.
- `/new` and `/resume` in the terminal are followed.
- The server starts with the first Codex session and stops with the last. While a turn is running it ignores a normal stop, so the engine forces it after 5 seconds and only then leaves. After a crash, the next engine ends the old server.
- Tests use a stand-in for the model (`probes/fake_model.py`), so they run the real Codex program without using a plan.
- Not tested with the real program yet: helpers, questions, file edits and network access. Their rules are covered by unit tests.

### How the office is drawn

- `npm run theme` models the rooms and people in 3D, once, and saves them as small images. The app only shows those images. `npm run theme christmas` draws one theme.
- All themes share `themes/layout.json`, so agents keep their places when the theme changes. What differs is described in `theme-studio/skins.ts`: lawn, plants, wall lights, hats, and extra things in the garden. A new theme is one more entry there.
- A theme's images are about 1 MB on disk. Only the chosen one is loaded. Diwali doesn't change how people look, so it uses Garden's images of them.
- Every image exists for day and night, with the same shapes. Only the set in use is loaded. The window's colours follow `prefers-color-scheme`, which the app sets for the whole window.
- The office is drawn at its own small size and enlarged in whole steps, so pixels stay sharp and drawing stays cheap.
- It is drawn from far to near, room by room, so walls and tables hide people correctly.
- The garden is one small piece of lawn that repeats, with a few trees, lamps and benches from the same models. It grows with the office and only ever stands beside the building, so it can't hide a room.
- One studio is exactly 112 pixels right and 38 down from the next. That is why any number of studios fits together without a seam.
- Showing a new picture costs the Mac about the same however little changed. So agents type in short bursts and then rest, and rest longer while a terminal is open. Nothing is drawn while the window is hidden, or while everyone rests and you use another app.
- Snow, leaves and the like (`air.ts`) are single pixels whose place follows from the time, so nothing is stored. While agents rest they get a picture every 0.6 seconds. Agents rest 3 seconds instead of 1.7, which keeps the number of pictures about the same as without them. More flakes cost almost nothing, more pictures do.
- With nobody at work, the air only moves while the window is in use.
- People walk at 30 pictures a second. A change of state is drawn at once.
- With Reduce Motion, nobody walks. They are simply where they belong.
- Hovering reads the terminal in the background at its real size and shows its last lines.

### The menu bar item and hidden text

- The item is a small person. When someone needs you, it turns red, raises a hand and shows how many wait. Its menu lists the sessions, and it works while the window is closed.
- It is a normal Mac menu instead of a second window, so it costs almost no memory. It is only built again when a name, state or request changes.
- Allow and Deny are only offered next to the whole request. Longer ones are opened in the window, because nobody should allow what they can't see. The request's own ID goes along with the answer.
- Sessions in Terminal are not in the menu, because the app only follows them while its window is visible.
- **Hide names and text** replaces every name with a number and covers panels, terminals and the library. The menu and notifications follow it, and older notifications are cleared. Nothing can be allowed from the menu while text is hidden.
- **Keep on top** works on every desktop, but not over full screen apps. macOS only allows that to apps without a Dock icon (**tested**).

### Bringing a chat in

1. The library lists past Claude Code and Codex chats by project. Claude's come from its chat files, of which only the start and end are read. Codex's come from its own server, started for a moment.
2. If the chat is closed, it resumes in a desk. If it's at a desk already, that desk opens.
3. If it's still open in Terminal and idle, **Move here** closes it there, then resumes it. If it's busy, you wait until it finishes. The app asks Claude to close and never forces it.

A chat must never be open in two places, because both would write to the same history. For Claude, the app checks which sessions run. Codex keeps a lock file for each open chat. Its background program can hold that lock for a while after a terminal is closed, and then the app says so instead of opening the chat.

**Claude sessions in Terminal** are read from the small status files Claude keeps for each running session, every two seconds and only while the window is visible. This needs no change to Claude's settings. They can be watched, but not answered, and they send no notification.

**After a crash or a restart of the Mac**, the engine still knows which chats were at a desk, from `desks.json`. It leaves the list when you stop a session or the agent ends by itself, but not when it was cut off. The app then offers to bring them back.

You get the conversation back, but not commands that were still running, or one-time permissions you had given.

### Claude Code and Codex together

- Every desk has a small badge showing which agent it is.
- Two sessions can be opened side by side. The office is hidden meanwhile.
- If two agents work in the same folder, the app warns you, because they can overwrite each other's changes. Later it can offer a separate Git worktree for each.
- **Handover, later:** one agent writes a short note on the goal, what's done and what's left. The other starts with that note in the same folder.

## What will be difficult

| Problem | Why | What we do |
|---|---|---|
| Quitting or restarting | Agents must not die with the window | The engine keeps them running. After a Mac restart, chats are resumed, but work in progress is lost |
| Writing our own engine | Keeping terminals alive and redrawing them exactly is detailed work | Keep it small, use proven libraries for the terminal basics, and test it with real Claude and Codex screens in step 1 |
| Several Codex sessions on one server | The server announces every chat to every terminal | Each terminal has its own relay, and its chat is taken from the reply to its own request |
| Codex's working folder | A shared server would start every chat in its own folder | The folder is always given with `-C`, and tested |
| Codex's server | If it stops, every Codex desk loses its connection | Restart it and rejoin the chats, which are saved on disk |
| Updates can break things | Codex labels its server command experimental, and some Claude files are undocumented | Keep each agent's code in its adapter, run `probes/` against new versions, and fall back to a plain terminal if a check fails |
| Memory | Claude Code sessions measured 259 and 333 MB. Codex measured 85 to 135 MB per terminal, plus about 230 MB once for its server | Start Codex only when needed. Offer to close desks that have been idle for long, since they can be resumed |
| Sessions outside the office | Another app's terminal can't be shown or typed into reliably | Claude sessions show their state only, until you move them in. Codex chats appear in the library, without live state |
| OK button safety | A newer request could replace the one on screen | Each OK carries the request's own ID, and expired ones are refused |
| Quick reply mixing with a half-typed message | Both use the same input line | The engine waits until the draft is sent or cleared |
| Plain-text questions | Both agents report them as finished | Show "Ready to review" with the last line, no alert |
| Clickable notifications | Tauri's standard support may not report clicks on a Mac | Write a small native part |
| Selling it later | Each company has rules on using its sign-in inside other products | Fine to plan for personal use. Check both sets of terms before any paid version |

## Security

- The app never reads `~/.codex/auth.json`, Claude credentials or `.key` files.
- Claude events go to an address only this Mac can reach, with a separate secret for each session. The secret is not visible in the list of running programs.
- The Codex connection uses a private socket file only your user account can open, not a network port.
- The window can only call a short list of Rust commands. It can't run arbitrary programs.
- Terminal text is treated as untrusted. Links open only when you click them.

## Code layout

```
agent-space/
  engine/src/
    server.rs    private socket, session list
    session.rs   one terminal
    status.rs    what an agent is doing, and its open requests
    desks.rs     remembers open chats, for after a restart
    claude.rs    Claude adapter
    hooks.rs     receives Claude's events
    codex.rs     Codex adapter
    relay.rs     sits between a Codex terminal and its server
  src-tauri/src/
    engine.rs    connection to the engine
    launch.rs    the engine's own copy, run by macOS
    menubar.rs   the item in the menu bar
    window.rs    the window's place, and keeping it on top
    remove.rs    takes the app off this Mac
    notify.rs    alerts and clicks
    chats.rs     past chats of both agents
    terminals.rs Claude sessions that run in Terminal
  src/
    App.tsx      sessions, and what is open
    OfficeView, Peek, SessionBar, SessionPanel, TerminalView, RequestCard, NewSession
    Library, TerminalSession
    onTop.ts     keeps the window above others
    privacy.ts   hides names and text
    scene/
      office.ts    who sits where, and how they walk there
      painter.ts   draws the rooms and people
      air.ts       draws snow, leaves and the like over the garden
      scene.ts     camera, names, pointer, and when to draw
      theme.ts     loads the chosen theme
  themes/        layout.json, theme.css, and one folder of images and skin.json per theme
  theme-studio/  3D models that produce the theme images
  probes/        checks against real Claude Code and Codex
```

Main libraries: Tauri 2 (version 3 is still an early test release), `portable-pty` for running terminals, xterm.js for display, React with TypeScript and Vite. Each project gets an `npm run check` that covers TypeScript and Rust.

## Build steps

Each step ends with something you can use, and with a check that must pass.

### Step 1: one real Claude session
- The engine, a Tauri window and one Claude session, with typing, resizing, copy and paste.
- Close and reopen the window while the agent is working.
- **Passes when** a normal task feels the same as in Terminal, the agent survives closing the window, and memory and CPU are measured.

### Step 2: raised hands
- Claude events, states, OK button, notification that opens the right session.
- **Passes when** permission, question, answer in terminal, deny and interrupt all raise and lower the hand correctly, and OK can't approve a different request.
- **Result, 28 December 2026:** all of these pass with real sessions, and the notification appears. Still to check by hand: clicking the notification opens the right session.

### Step 3: Codex and many sessions
- The shared adapter interface, the Codex adapter, session bar, folder warning.
- **Passes when** two Claude and two Codex sessions run together and behave the same in the app.
- **Result, 28 December 2026:** passes with two Claude and three Codex sessions at once. The app uses 186 MB with one Claude session open, measured with `footprint`, which is what Activity Monitor shows.

### Step 4: the pixel office
- Theme images made from the sketch, rooms, desks, walking, peek, session details, robots.
- **Passes when** every state is visible, and the memory and CPU targets in the PRD are met with six desks.
- **Result, 28 December 2026:** every state is visible, tested with sample sessions and with real Codex output in the hover view. With six agents, the page and its web engine use about 160 MB, or about 200 MB with a terminal open. CPU is 2 to 4.5% of one core while calm and under 0.5% when hidden. Walking costs more for a few seconds. The app's own Rust part adds about 15 MB. These were measured in a test window with the Mac's web engine, so a day of real use still has to confirm them.

### Step 5: moving in
- Bring in old chats, restore after quitting, show outside Claude sessions, side-by-side view.
- **Passes when** a chat moves from Terminal to the office with its history, and nothing is lost after a restart.
- **Result, 28 December 2026:** passes with real programs. A Claude chat moved out of another terminal with its history. A Claude and a Codex chat both came back after the engine was killed. The Mac itself was not restarted for this. The garden adds about 0.4% of one core and under 10 MB, so the calm office with six agents now uses 3 to 4% in the test window.

### Step 6: all-day use
- Menu bar item, keep on top, hide text, clean removal, and the engine's own copy. Then two weeks of real use.
- **Passes when** the PRD's "version one is done when" list is true.
- **Result, 28 December 2026:** everything is built. A test copy of the app, with its own identity, showed a waiting agent in the menu, allowed its request, kept the agent running after quitting, and then removed itself with all its files. macOS would ask before agents open Documents, Desktop or Downloads, and doesn't refuse. The two weeks of real use are still to come.

### Themes
- Christmas, Halloween, Diwali, Blossom and Beach next to Garden, and a menu to choose one.
- **Passes when** changing the theme moves nobody, loads only that theme, and costs no more than before.
- **Result, 28 December 2026:** passes. With six agents in the dark, the version before, Garden, Christmas and Diwali all used 3.2 to 3.5% of one core and 154 to 182 MB when measured side by side. Snow and the like came later the same day. Over four rounds, the version before used 4.2% on average, Christmas with snow 4.4% and Diwali with sparks 4.6%.

### After version one
Handover between agents, separate worktrees, a third agent, voice, open-source release.

**Why Claude comes before Codex, and the office comes fourth:** the sessions are the risky part. If they don't feel as good as Terminal, no scene will save the app.
