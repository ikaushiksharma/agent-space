# Agent Space

A Mac app that shows your coding agents at work in a small pixel office, and lets you answer them from there.

**Status:** early. The app runs real Claude Code sessions in a plain window. Raised hands, Codex and the office come next. See the [requirements](docs/PRD.md) and the [implementation plan](docs/IMPLEMENTATION.md).

## Run it

You need Node.js, Rust, Apple's command line tools, and [Claude Code](https://code.claude.com) installed and signed in.

```sh
npm install
npm run dev      # with live reload
npm run build    # optimised app at target/release/agent-space
npm run check    # types, formatting, lint and tests
```

## How it works

```
window (React, xterm.js) ── Rust app ── private socket ── engine ── claude
```

- **`engine/`** is a small background program that owns the terminals. Agents keep working when the window closes.
- **`src-tauri/`** connects the window to the engine and starts it when needed.
- **`src/`** is the window.
- **`sketches/`** are clickable design ideas with sample agents.
- **`probes/`** are checks against the real Claude Code and Codex.

The engine keeps running until its last session ends and the window is closed. Its socket lives in `~/Library/Application Support/dev.kaushik.agentspace`, which only your user account can open.
