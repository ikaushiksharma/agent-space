# Probes

Small checks that run the real Claude Code and Codex programs and confirm the behaviour the app depends on. Run them again after either program updates. They use a little of your plan's usage.

Give each one an empty test folder. The two shared-terminal checks also need a short path for a socket file.

```sh
python3 -I probes/claude_approve_and_resume.py /path/to/empty-folder
python3 -I probes/claude_terminal_answer_and_question.py /path/to/empty-folder
python3 -I probes/codex_direct.py /path/to/empty-folder
python3 -I probes/codex_shared_terminal.py /path/to/empty-folder /tmp/office.sock
python3 -I probes/codex_terminal_answer.py /path/to/empty-folder /tmp/office.sock
```

The Codex checks delete the test chats they create. The Claude checks leave theirs in the chat history, and mark the test folder as trusted.
