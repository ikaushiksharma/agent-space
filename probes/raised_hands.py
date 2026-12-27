"""Checks with real Claude and Codex sessions that the hand goes up and comes down, for each way of answering.

  raised_hands.py <engine program> <empty folder> <case>...

Claude cases: allow deny yes no escape question helper helper-terminal interrupt
Codex cases:  codex-allow codex-deny codex-yes codex-no codex-escape codex-interrupt codex-new
              codex-resume
The model behind Codex is a stand-in (see fake_model.py), so those use no plan. Claude uses a little of yours.

It runs an engine of its own, so an open app is not touched. The cases run at the same time.
"""
import json, os, socket, struct, subprocess, sys, tempfile, threading, time, uuid

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))
import fake_model

program, base, cases = sys.argv[1], os.path.realpath(sys.argv[2]), sys.argv[3:]
SLOW = "Use Bash to run exactly, in the foreground: sleep 8; touch probe.txt"
HELPER = ("Use the Agent tool to start one general-purpose subagent whose only job is to run this one Bash command: "
          "sleep 4; touch probe.txt. Do not run it yourself.")
PROMPTS = {
    "question": 'Call AskUserQuestion once: question "Tea or coffee?", header "Drink", options Tea and Coffee. Then stop.',
    "interrupt": "Write a 600 word story about a lighthouse. Text only, no tools.",
    "helper": HELPER, "helper-terminal": HELPER,
}
KEYS = {"yes": [b"\r"], "no": [b"\x1b[A", b"\r"], "escape": [b"\x1b"], "question": [b"\r"], "interrupt": [b"\x1b"]}
CODEX_PROMPTS = {"interrupt": "SLOW", "new": "one", "resume": "one"}
CODEX_KEYS = {"yes": [b"y"], "no": [b"n"], "escape": [b"\x1b"]}


class Window:
    def __init__(self, path, session):
        self.session = session
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(path)
        self.next, self.status, self.replies, self.screen = 0, {}, {}, b""
        self.changed = threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        file = self.socket.makefile("rb")
        while head := file.read(4):
            body = file.read(struct.unpack("<I", head)[0])
            with self.changed:
                if body[0] == 0:
                    message = json.loads(body[1:])
                    if message["type"] == "status" and message["session"] == self.session:
                        self.status = message["status"]
                    elif "id" in message:
                        self.replies[message["id"]] = message
                else:
                    self.screen += body[2 + body[1]:]
                self.changed.notify_all()

    def wait(self, test, seconds, what):
        with self.changed:
            if not self.changed.wait_for(test, seconds):
                raise AssertionError(f"waited {seconds} s for: {what}. Status: {json.dumps(self.status)[:600]}")

    def frame(self, body):
        self.socket.sendall(struct.pack("<I", len(body)) + body)

    def ask(self, command, **fields):
        self.next += 1
        mine = self.next
        self.frame(b"\0" + json.dumps({"id": mine, "command": command, **fields}).encode())
        self.wait(lambda: mine in self.replies, 10, f"reply to {command}")
        return self.replies[mine]

    def press(self, session, keys):
        for key in keys:
            self.frame(b"\3" + bytes([len(session)]) + session.encode() + key)
            time.sleep(0.4)


def check_codex(case, path):
    folder, session = f"{base}/codex-{case}", str(uuid.uuid4())
    made = folder + "/probe.txt"
    if os.path.exists(made):
        os.remove(made)
    window = Window(path, session)
    argv = ["codex", "-C", folder, "--", CODEX_PROMPTS.get(case, "RUN sleep 5; touch probe.txt")]
    reply = window.ask("start", session=session, cwd=folder, argv=argv, agent="codex", cols=100, rows=36)
    assert reply["type"] == "ok", reply
    window.ask("attach", session=session)
    hand = lambda: window.status.get("requests")
    state = lambda: window.status.get("activity")
    info = lambda: next(item for item in window.ask("list")["sessions"] if item["session"] == session)
    try:
        window.wait(lambda: window.status.get("prompt"), 20, "the prompt")
        if case == "interrupt":
            time.sleep(2)
            assert state() == "working" and not hand(), window.status
            window.press(session, [b"\x1b"])
            window.wait(lambda: state() == "idle", 5, "idle after Esc")
            return "went idle, hand never up"
        if case == "new":
            window.wait(lambda: state() == "finished", 10, "finished")
            first = info()["chat"]
            window.press(session, [b"/new", b"\r"])
            window.wait(lambda: state() == "idle" and not window.status["prompt"], 5, "a fresh chat")
            time.sleep(1)
            window.press(session, [b"two", b"\r"])
            window.wait(lambda: window.status["prompt"] == "two" and state() == "finished", 10, "the second answer")
            assert info()["chat"] != first
            return "followed the terminal to its new chat"
        if case == "resume":
            window.wait(lambda: state() == "finished", 10, "finished")
            chat = info()["chat"]
            window.ask("stop", session=session)
            time.sleep(1.5)
            argv = ["codex", "resume", chat, "-C", folder]
            window.status = {}
            window.ask("start", session=session, cwd=folder, argv=argv, agent="codex", cols=100, rows=36)
            window.wait(lambda: state() == "idle", 15, "the old chat")
            window.press(session, [b"two", b"\r"])
            window.wait(lambda: window.status["prompt"] == "two" and state() == "finished", 10, "the second answer")
            assert info()["chat"] == chat
            return "the same chat went on after a restart"
        window.wait(hand, 15, "the hand to go up")
        request = hand()[0]
        assert "sleep 5; touch probe.txt" in request["detail"], request
        time.sleep(1.5)
        began = time.time()
        if case in CODEX_KEYS:
            window.press(session, CODEX_KEYS[case])
        else:
            reply = window.ask("answer", session=session, request=request["id"], answer=case)
            assert reply["type"] == "ok", reply
        window.wait(lambda: not hand(), 5, "the hand to go down")
        lowered, early = time.time() - began, not os.path.exists(made)
        window.wait(lambda: state() == ("idle" if case in ("no", "escape") else "finished"), 15, "the end")
        assert os.path.exists(made) == (case in ("allow", "yes")), f"file made: {os.path.exists(made)}"
        return (f"hand down after {lowered:.1f} s, {'before the command ended' if early and os.path.exists(made) else 'nothing ran'}, "
                f"now {state()}; showed {request['detail'][:60]!r}; name {window.status['name']!r}")
    finally:
        window.ask("stop", session=session)


def check(case, path):
    if case.startswith("codex-"):
        return check_codex(case.removeprefix("codex-"), path)
    folder, session = f"{base}/{case}", str(uuid.uuid4())
    os.makedirs(folder, exist_ok=True)
    made = folder + "/probe.txt"
    if os.path.exists(made):
        os.remove(made)
    window = Window(path, session)
    argv = ["claude", "--model", "haiku", "--permission-mode", "manual", "--session-id", session, "--",
            PROMPTS.get(case, SLOW)]
    window.ask("start", session=session, cwd=folder, argv=argv, agent="claude", cols=100, rows=36)
    window.ask("attach", session=session)
    hand = lambda: window.status.get("requests")
    state = lambda: window.status.get("activity")
    try:
        try:
            window.wait(lambda: b"trust" in window.screen.lower() or window.status.get("prompt"), 12, "Claude to start")
        finally:
            time.sleep(0.8)
        if not window.status.get("prompt"):
            window.press(session, [b"\x1b[B", b"\r"])
        window.wait(lambda: window.status.get("prompt"), 12, "the prompt")
        if case == "interrupt":
            time.sleep(3)
            window.press(session, KEYS[case])
            window.wait(lambda: state() == "idle", 5, "idle after Esc")
            return "went idle, hand never up" if not hand() else "HAND UP"
        window.wait(hand, 30, "the hand to go up")
        request = hand()[0]
        if "helper" in case:
            assert request["helper"] and request["only_here"], request
        time.sleep(2)
        began = time.time()
        if case in KEYS:
            window.press(session, KEYS[case])
        elif case == "helper-terminal":
            window.ask("answer", session=session, request=request["id"], answer="terminal")
            window.wait(lambda: hand() and not hand()[0]["only_here"], 3, "the hand to stay up")
            time.sleep(2.5)
            began = time.time()
            window.press(session, [b"\r"])
        else:
            reply = window.ask("answer", session=session, request=request["id"],
                               answer="deny" if case == "deny" else "allow")
            assert reply["type"] == "ok", reply
        window.wait(lambda: request["id"] not in [other["id"] for other in hand()], 5, "the hand to go down")
        lowered = time.time() - began
        early = not os.path.exists(made)
        if case in ("no", "escape"):
            window.wait(lambda: state() == "idle", 5, "idle")
        elif "helper" not in case:
            window.wait(lambda: state() == "finished", 25, "finished")
        else:
            end = time.time() + 12
            while not os.path.exists(made) and time.time() < end:
                time.sleep(0.2)
        wanted = case in ("allow", "yes", "helper", "helper-terminal")
        assert os.path.exists(made) == wanted, f"file made: {os.path.exists(made)}"
        return (f"hand down after {lowered:.1f} s, {'before the command ended' if early and wanted else 'nothing ran'}, "
                f"now {state()}; showed {request['summary']!r}: {request['detail'][:50]!r}; name {window.status['name']!r}")
    finally:
        window.ask("stop", session=session)


failed = False


def run(case, path):
    global failed
    try:
        print(f"PASS {case}: {check(case, path)}", flush=True)
    except Exception as error:
        failed = True
        print(f"FAIL {case}: {type(error).__name__} {error}", flush=True)


with tempfile.TemporaryDirectory(prefix="as probe ") as folder:
    os.mkdir(folder + "/codex-home")
    for case in cases:
        os.makedirs(f"{base}/{case}", exist_ok=True)
    fake_model.start(folder + "/codex-home", *(f"{base}/{case}" for case in cases))
    engine = subprocess.Popen([program, folder], env=os.environ | {"CODEX_HOME": folder + "/codex-home"})
    try:
        while not os.path.exists(folder + "/engine.sock"):
            time.sleep(0.05)
        time.sleep(0.2)
        threads = [threading.Thread(target=run, args=(case, folder + "/engine.sock")) for case in cases]
        [thread.start() for thread in threads]
        [thread.join() for thread in threads]
        end = time.time() + 7
        while (left := subprocess.run(["pgrep", "-f", folder + "/codex-"], capture_output=True, text=True).stdout.split()) and time.time() < end:
            time.sleep(0.3)
        sockets = [name for name in os.listdir(folder) if name.startswith("codex-") and name != "codex-home"]
        print("left behind:", left, sockets)
        failed = failed or bool(left or sockets)
    finally:
        engine.kill()
sys.exit(failed)
