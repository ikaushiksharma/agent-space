"""Talks to the running engine from a script, to check the app with real sessions.

  engine_client.py list
  engine_client.py start <folder> <task>     (Claude's small model, asks before every action)
  engine_client.py read <session> [seconds]  (prints the remembered terminal as plain text)
  engine_client.py type <session> <text>     (\\r is Enter, \\e is Escape)
  engine_client.py stop <session>

Set AGENT_SPACE_FOLDER to reach a test copy of the app that was started with the same value.
"""
import json, os, re, socket, struct, sys, time, uuid

FOLDER = os.environ.get("AGENT_SPACE_FOLDER") or "~/Library/Application Support/dev.kaushik.agentspace"
SOCKET = os.path.expanduser(FOLDER + "/engine.sock")
JSON, REPLAY, OUTPUT, INPUT = range(4)


class Engine:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(SOCKET)
        self.buffer, self.next = b"", 0

    def send(self, kind, payload):
        self.socket.sendall(struct.pack("<I", len(payload) + 1) + bytes([kind]) + payload)

    def frame(self, timeout):
        self.socket.settimeout(timeout)
        while len(self.buffer) < 4 or len(self.buffer) < 4 + struct.unpack("<I", self.buffer[:4])[0]:
            data = self.socket.recv(1 << 16)
            if not data:
                raise ConnectionError("engine closed")
            self.buffer += data
        end = 4 + struct.unpack("<I", self.buffer[:4])[0]
        body, self.buffer = self.buffer[4:end], self.buffer[end:]
        if body[0] == JSON:
            return JSON, json.loads(body[1:])
        return body[0], body[2 + body[1]:]

    def ask(self, command, **fields):
        self.next += 1
        self.send(JSON, json.dumps({"id": self.next, "command": command, **fields}).encode())
        while True:
            kind, message = self.frame(10)
            if kind == JSON and message.get("id") == self.next:
                return message


def plain(data):
    data = re.sub(rb"\x1b\[\d*C", b" ", data)
    data = re.sub(rb"\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b\[[0-9;?<>=]*[a-zA-Z]|\x1b[=>()78][0-9A-Z]?", b"", data)
    lines = data.decode("utf8", "replace").replace("\r", "\n").split("\n")
    return "\n".join(line.rstrip() for line in lines if line.strip())


def main():
    engine, action, args = Engine(), sys.argv[1], sys.argv[2:]
    if action == "list":
        print(json.dumps(engine.ask("list")["sessions"], indent=1))
    elif action == "start":
        session = str(uuid.uuid4())
        argv = ["claude", "--model", "haiku", "--permission-mode", "manual", "--session-id", session, "--", args[1]]
        print(session, engine.ask("start", session=session, cwd=args[0], argv=argv, agent="claude", cols=100, rows=30))
    elif action == "stop":
        print(engine.ask("stop", session=args[0]))
    elif action == "type":
        session, text = args[0].encode(), args[1].replace("\\r", "\r").replace("\\e", "\x1b").encode()
        engine.send(INPUT, bytes([len(session)]) + session + text)
        print(engine.ask("list")["type"])
    elif action == "read":
        engine.next += 1
        engine.send(JSON, json.dumps({"id": engine.next, "command": "attach", "session": args[0]}).encode())
        seen, end = b"", time.time() + float(args[1] if len(args) > 1 else 1)
        while (left := end - time.time()) > 0:
            try:
                kind, data = engine.frame(left)
            except TimeoutError:
                break
            if kind in (REPLAY, OUTPUT):
                seen += data
        print(plain(seen)[-1500:])


main()
