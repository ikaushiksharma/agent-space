"""Checks with real Claude sessions that the hand goes up and comes down, for each way of answering.

  raised_hands.py <engine program> <empty folder> <case>...

Cases: allow deny yes no escape question helper helper-terminal interrupt
It runs an engine of its own, so an open app is not touched. The cases run at the same time.
"""
import json, os, socket, struct, subprocess, sys, tempfile, threading, time, uuid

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


def check(case, path):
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


with tempfile.TemporaryDirectory(prefix="as-") as folder:
    engine = subprocess.Popen([program, folder])
    try:
        while not os.path.exists(folder + "/engine.sock"):
            time.sleep(0.05)
        time.sleep(0.2)
        threads = [threading.Thread(target=run, args=(case, folder + "/engine.sock")) for case in cases]
        [thread.start() for thread in threads]
        [thread.join() for thread in threads]
        time.sleep(1)
    finally:
        engine.kill()
sys.exit(failed)
