# Handoff

As of 28 December 2026. Read this first when you continue the work, as a person or as an agent. What the app should do is in [PRD.md](PRD.md), and how it works is in [IMPLEMENTATION.md](IMPLEMENTATION.md).

## Where things stand

All six build steps of version one are done, plus six themes. **What's missing is real use:** the plan asks for two weeks of it before version one counts as finished.

- The code is on GitHub in a private repo, branch `main`.
- The newest app is `target/themes/Agent Space.app`. The apps in `target/step-6` and `target/release/bundle` are older. `target/` is not in Git, so on another computer run `npm run build`.
- `npm run check` passes: 13 tests for the office and themes, and 50 for the Rust parts. Five more Rust tests are skipped by default, because they need real chats or start real background jobs.

## Built in this session

| Part | What it does |
|---|---|
| Engine | Its own background program that keeps agents running when the window closes or the app is updated |
| Claude Code and Codex | Real sessions side by side, with Allow and Deny from the office |
| Office | Studios per project, a kitchen, a review room, a library and an entrance. Helpers appear as small robots |
| Moving in | Older chats, Claude sessions from Terminal, and sessions that were cut off by a crash |
| All-day use | Menu bar item, silent notifications, keep on top, hide names and text, clean removal |
| Look | Light and dark, and six themes: Garden, Christmas, Halloween, Diwali, Blossom and Beach, each with something small drifting over the garden |

## Still to check by hand

These were tested only through automated checks, a test copy, or not at all:

- [ ] Clicking a notification opens the right session.
- [ ] The menu bar menu, the pin button and the theme menu, clicked in the real app.
- [ ] The question that **Remove Agent Space…** asks. Everything after it was tested on a test copy.
- [ ] One real Codex session that edits a file. Helpers, questions and network access in Codex are also only covered by unit tests.
- [ ] Getting sessions back after the Mac itself restarts. Only a killed engine was tested.
- [ ] CPU and memory over a full day. The numbers so far come from a test window.

## Next

1. Use it for real work and write down what gets in the way.
2. Fix that before adding anything.
3. Then choose from the list after version one: handing work from one agent to another, separate worktrees, a third agent, voice, open-source release.

**Open decisions:** the name, and whether a plain question at the end of an answer should also raise a hand.

**Before going open source:** add a licence, and a page with the licences of the installed libraries.

## Decisions to keep

- **A hand goes up only** for a permission or a question. Red clothes and red screens mean exactly that, so no theme uses red for anything large.
- **Allow answers the request that is shown**, never a different one.
- **Notifications have no sound.**
- **A menu bar item, not a small second window.** The small window was built and then replaced.
- **Our own code, art and style.** Other apps gave ideas. Nothing is copied from them, and no file or commit names them.
- **Clean rather than busy.** Decorations and movement stay in the garden, never over a room, an agent or a name.
- **Low memory and CPU come first.** If something costs too much, leave it out.

## Performance

Limits: 250 MB with six agents, 5% of one core while calm, and about 0% when hidden.

| Six agents, calm, measured side by side | CPU, share of one core |
|---|---|
| Without snow | 4.2% |
| Christmas with snow | 4.4% |
| Diwali with sparks | 4.6% |

Memory stayed under 190 MB. These numbers include about one point for the test window itself.

**The rule behind it:** every new picture costs about the same however little changed. So count pictures, not details. The first version of the snow drew more pictures and used 6%. `scene.ts` decides when a picture is drawn.

**Terminal output waits for the window.** Everything sent to the window piles up in its memory if it can't draw it in time. Without a limit, 15 seconds of output at full speed froze the app, at 300% CPU and more than 5 GB. So `screen.rs` sends the next piece only after the window has drawn the last one. A window that is more than 1 MB behind skips ahead to the latest screen. With this, the same test stays under 350 MB.

## Working on it

- **Never stop the engine without looking at what runs in it.** It holds the user's real sessions. To try the whole app, build a copy with another identifier.
- For the engine alone, set `AGENT_SPACE_FOLDER` to an empty folder. It then runs separately from the real one.
- macOS asks again for access to folders when the engine program changes. A change to the window alone doesn't cause that.
- Don't replace an app while it is running. Build to another place.
- Test Codex with `probes/fake_model.py`, so it doesn't use up a plan.
- Measure CPU with the window visible. A hidden one pauses and looks far too cheap. Compare the old and new version at the same time, because other programs change the numbers.
- A new theme is one entry in `theme-studio/skins.ts`. Then run `npm run theme <name>`, which needs Google Chrome.
- If a new engine version changes the messages between app and engine, raise `VERSION` in `engine/src/protocol.rs`.
- `.github/workflows/release.yml` publishes a release for every push to `main`. It uses the Rust version named at the top, so raise that when you move to a newer one. GitHub's free plan covers roughly 190 minutes a month on its Macs for a private repo.

## Known gaps

- **The window checks are not in the repo.** About 150 checks open the window in a hidden Chrome with sample agents. They cover the office, library, themes and dark mode. They were written as throwaway scripts in a temporary folder, together with the CPU measuring script, and can disappear when the Mac restarts. `npm run check` does not include them.
- "Keep on top" can't float over another app in full screen, because macOS doesn't allow it for an app with a Dock icon.
- Claude sessions in Terminal can be watched and moved in, but not answered from the office. Codex sessions in Terminal don't appear.
- With Christmas, two pixels stick out where the snowy roofs of two studios meet.
