# Agent Space

A Mac app that shows your coding agents at work in a small pixel office, and lets you answer them from there.

**Status:** early. The app runs real Claude Code and Codex sessions in a pixel-art office. Working agents sit in their project's studio, finished ones wait in the review room and free ones are in the kitchen. An agent that needs you raises its hand, and you can allow or deny from there. Older chats continue from the library, and Claude sessions that run in Terminal appear in the office and can be moved in. Using it all day, with a small window that stays on top, comes next. See the [requirements](docs/PRD.md) and the [implementation plan](docs/IMPLEMENTATION.md).

## Run it

You need Node.js, Rust, Apple's command line tools, and Claude Code or Codex installed and signed in.

```sh
npm install
npm run dev      # with live reload
npm run build    # the app, in target/release/bundle/macos
npm run check    # types, formatting, lint and tests
```

## How it works

```
window (React, xterm.js) ── Rust app ── private socket ── engine ── claude, codex
```

- **`engine/`** is a small background program that owns the terminals. Agents keep working when the window closes.
- **`src-tauri/`** connects the window to the engine and starts it when needed.
- **`src/`** is the window.
- **`sketches/`** are clickable design ideas with sample agents.
- **`probes/`** are checks against the real Claude Code and Codex.

Closing the window hides it, so notifications still arrive. Cmd+Q quits the app, and the agents keep working. The engine stops once its last session has ended and the app has quit. If the Mac restarts while sessions are open, the app offers to bring them back.

Notifications need the built app. They don't appear with `npm run dev`.

The engine's socket lives in `~/Library/Application Support/dev.kaushik.agentspace`, which only your user account can open.
