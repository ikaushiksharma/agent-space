# Agent Space

A Mac app that shows your coding agents at work in a small pixel office, and lets you answer them from there.

**Status:** early. The app runs real Claude Code and Codex sessions in a pixel-art office. Working agents sit in their project's studio, finished ones wait in the review room and free ones are in the kitchen. An agent that needs you raises its hand, and you can allow or deny from there. Older chats continue from the library, and Claude sessions that run in Terminal appear in the office and can be moved in. An item in the Mac's menu bar shows who needs you and takes short answers. Names and text can be hidden while you share your screen. The office comes in six themes: Garden, Christmas, Halloween, Diwali, Blossom and Beach. See the [requirements](docs/PRD.md), the [implementation plan](docs/IMPLEMENTATION.md), and the [handoff](docs/HANDOFF.md) for what comes next.

## Run it

You need Node.js, Rust, Apple's command line tools, and Claude Code or Codex installed and signed in.

```sh
npm install
npm run dev      # with live reload
npm run build    # the app, in target/release/bundle/macos
npm run check    # types, formatting, lint and tests
npm run theme    # draws the themes' images again, needs Google Chrome
```

## Releases

Every push to `main` is checked and built by GitHub, and published under **Releases** as `v0.1.<number>`. If a check fails, nothing is published. For the next larger version, change `version` in `src-tauri/tauri.conf.json`. To push without a release, put `[skip ci]` in the message of the last commit.

The app isn't notarized by Apple, so macOS blocks a downloaded copy the first time. Open it once, then choose **System Settings > Privacy & Security > Open Anyway**.

## How it works

```
window (React, xterm.js) ── Rust app ── private socket ── engine ── claude, codex
```

- **`engine/`** is a small background program that owns the terminals. Agents keep working when the window closes.
- **`src-tauri/`** connects the window to the engine and starts it when needed.
- **`src/`** is the window.
- **`themes/`** holds the images of each theme. **`theme-studio/`** draws them, and `skins.ts` there is where a theme is described.
- **`sketches/`** are clickable design ideas with sample agents.
- **`probes/`** are checks against the real Claude Code and Codex.

Closing the window hides it, so notifications still arrive. Cmd+Q quits the app, and the agents keep working. The engine stops once its last session has ended and the app has quit. If the Mac restarts while sessions are open, the app offers to bring them back.

The engine runs from its own copy in `~/Library/Application Support/dev.kaushik.agentspace`, started by macOS. So quitting or updating the app doesn't cost running agents their access to your folders. macOS asks once whether "Agent Space" may open protected folders such as Documents, and again only after the engine itself has changed.

To remove everything, choose **Agent Space > Remove Agent Space…** in the menu bar. It stops all sessions, deletes the app's files and moves the app to the Trash. Your chats stay with Claude Code and Codex.

Notifications need the built app. They don't appear with `npm run dev`.

The engine's socket lives in `~/Library/Application Support/dev.kaushik.agentspace`, which only your user account can open.
