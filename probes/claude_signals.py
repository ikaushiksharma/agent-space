"""Shows which events a real Claude session sends for one way of answering a request.

  claude_signals.py <empty folder> <yes|yes-long|no|escape|question|question-escape|hook-deny|helper|
                                    helper-allow|helper-release|two|interrupt>

Prints each event with its time, changes to the terminal's title, and when Claude drops a request we are
still holding open.
"""
import fcntl, http.server, json, os, pty, re, select, signal, struct, sys, termios, threading, time, uuid

folder, case = os.path.realpath(sys.argv[1]), sys.argv[2]
session, token, began = str(uuid.uuid4()), uuid.uuid4().hex, time.time()
seen = []
EVENTS = ["UserPromptSubmit", "PreToolUse", "PermissionRequest", "PostToolUse", "PostToolUseFailure", "Notification",
          "SubagentStart", "SubagentStop", "Stop", "StopFailure", "Interrupt", "SessionEnd"]


def note(name, **more):
    seen.append(name)
    print(f"{time.time() - began:5.1f}  {name}  {json.dumps(more)[:420]}", flush=True)


class Hooks(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        event = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        name = event["hook_event_name"]
        skip = {"hook_event_name", "session_id", "transcript_path", "cwd", "permission_mode", "tool_response"}
        note(name, **{key: value for key, value in event.items() if key not in skip})
        if self.headers["Authorization"] != f"Bearer {token}":
            note("(WRONG TOKEN)")
        reply = b""
        if name == "PermissionRequest":
            if case == "helper-release":
                time.sleep(2)
                note("(released to the terminal)")
            elif case == "helper-allow":
                time.sleep(2)
                note("(allowed by us)")
                reply = json.dumps({"hookSpecificOutput": {"hookEventName": name, "decision": {"behavior": "allow"}}}).encode()
            elif case == "hook-deny":
                time.sleep(1)
                decision = {"behavior": "deny", "message": "The user said no."}
                reply = json.dumps({"hookSpecificOutput": {"hookEventName": name, "decision": decision}}).encode()
            else:
                ready = select.select([self.connection], [], [], 30)[0]
                note("(dropped by Claude)" if ready else "(still held after 30 s)", request=event.get("tool_name"))
        try:
            self.send_response(200)
            self.send_header("Content-Length", str(len(reply)))
            self.end_headers()
            self.wfile.write(reply)
        except OSError:
            pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hooks)
threading.Thread(target=server.serve_forever, daemon=True).start()
hook = {"type": "http", "url": f"http://127.0.0.1:{server.server_port}/", "timeout": 86400, "allowedEnvVars": ["PROBE_TOKEN"],
        "headers": {"Authorization": "Bearer $PROBE_TOKEN"}}
settings = json.dumps({"hooks": {name: [{"hooks": [hook]}] for name in EVENTS}})
env = {key: value for key, value in os.environ.items() if not key.startswith("CLAUDE")} | {"TERM": "xterm-256color", "PROBE_TOKEN": token}
prompt = {
    "helper": "Use the Agent tool to start one general-purpose subagent whose only job is to run this Bash command: "
              "sleep 5; touch probe.txt. Do not run it yourself.",
    "two": "In one single message make two parallel Bash calls: touch one.txt and touch probe.txt",
    "interrupt": "Write a 600 word story about a lighthouse. Text only, no tools.",
}.get(case.replace("-allow", "").replace("-release", ""), "Use Bash to run exactly: touch probe.txt")
if case == "yes-long":
    prompt = "Use Bash to run exactly, in the foreground: sleep 9; touch probe.txt"
if case.startswith("question"):
    prompt = 'Call AskUserQuestion once: question "Tea or coffee?", header "Drink", options Tea and Coffee. Then stop.'

pid, terminal = pty.fork()
if pid == 0:
    os.chdir(folder)
    os.execvpe("claude", ["claude", "--model", "haiku", "--permission-mode", "manual", "--session-id", session,
                          "--settings", settings, "--", prompt], env)
fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 100, 0, 0))


screen, titles = [], []


def read(seconds, until=lambda: False):
    data, end = b"", time.time() + seconds
    while time.time() < end and not until():
        if select.select([terminal], [], [], 0.1)[0]:
            try:
                chunk = os.read(terminal, 65536)
            except OSError:
                break
            data += chunk
            screen.append(chunk)
            for title in re.findall(rb"\x1b\](.*?)(?:\x07|\x1b\\)", chunk):
                if not titles or titles[-1] != title:
                    titles.append(title)
                    note("(terminal code)", text=title.decode("utf8", "replace")[:90])
    return data


def press(keys):
    note("(pressed)", keys=repr(keys))
    os.write(terminal, keys)


try:
    if b"trust" in read(6, lambda: "UserPromptSubmit" in seen).lower() and "UserPromptSubmit" not in seen:
        press(b"\x1b[B"); time.sleep(0.5); press(b"\r")
    read(9 if case == "interrupt" else 25, lambda: "PermissionRequest" in seen)
    read(4.5 if case == "helper-release" else 2.5)
    if case in ("yes", "yes-long", "helper", "helper-release", "question"):
        press(b"\r")
    elif case == "two":
        press(b"\r"); read(3); press(b"\r")
    elif case == "no":
        press(b"\x1b[A"); time.sleep(0.4); press(b"\r")
    elif case.endswith("escape") or case == "interrupt":
        press(b"\x1b")
    before = len(screen)
    read(18 if case == "yes-long" or "helper" in case else 12, lambda: "Stop" in seen and "helper" not in case)
    after = re.sub(rb"\x1b\[\d*C", b" ", b"".join(screen[before:] if "helper" not in case else screen))
    after = re.sub(rb"\x1b\[[0-9;?<>=]*[a-zA-Z]|\x1b\].*?(\x07|\x1b\\)", b"", after).decode("utf8", "replace")
    print("screen:", re.sub(r"\s*[\r\n]+", "\n", after)[-1100:])
    print("file made:", os.path.exists(folder + "/probe.txt"), flush=True)
finally:
    os.kill(pid, signal.SIGTERM)
    read(1.5)
    os.waitpid(pid, os.WNOHANG)
