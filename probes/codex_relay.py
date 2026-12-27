"""Shows what passes between a real Codex terminal and its server for one way of answering.

  codex_relay.py <empty folder> <allow|deny|yes|no|escape|interrupt|new|question>

One server is started in another folder. The terminal reaches it through our relay, which reads along and
answers on the terminal's own connection. The model is a stand-in (see fake_model.py), so this uses no plan and
leaves no chats behind.
"""
import fcntl, json, os, pty, re, select, signal, socket, struct, subprocess, sys, tempfile, termios, threading, time

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))
import fake_model

folder, case = os.path.realpath(sys.argv[1]), sys.argv[2]
work = tempfile.mkdtemp(prefix="cx-")
SERVER, RELAY = work + "/server.sock", work + "/relay.sock"
began, seen, asked, hidden = time.time(), [], [], set()
QUIET = re.compile(r"delta|Delta|tokenUsage|rateLimits|mcpServer|skills|hook/|account/|configWarning|rawResponse|app/list")


def note(name, value=""):
    print(f"{time.time() - began:5.1f}  {name}  {json.dumps(value)[:330] if value != '' else ''}", flush=True)


def frames(data):
    """Splits complete WebSocket frames off the front. Returns [(whole frame, final, op, payload)], rest."""
    found = []
    while len(data) >= 2:
        size, at = data[1] & 127, 2
        if size == 126:
            if len(data) < 4: break
            size, at = struct.unpack(">H", data[2:4])[0], 4
        elif size == 127:
            if len(data) < 10: break
            size, at = struct.unpack(">Q", data[2:10])[0], 10
        key = data[at:at + 4] if data[1] & 128 else None
        at += 4 if key else 0
        if len(data) < at + size: break
        body = data[at:at + size]
        if key:
            body = (int.from_bytes(body, "big") ^ int.from_bytes((key * (size // 4 + 1))[:size], "big")).to_bytes(size, "big")
        found.append((data[:at + size], bool(data[0] & 128), data[0] & 15, body))
        data = data[at + size:]
    return found, data


def client_frame(message):
    body = json.dumps(message).encode()
    size = len(body)
    head = bytes([0x81, 0x80 | size]) if size < 126 else bytes([0x81, 0xFE]) + struct.pack(">H", size)
    return head + b"\0\0\0\0" + body


def relay(client):
    server = socket.socket(socket.AF_UNIX)
    server.connect(SERVER)
    lock = threading.Lock()

    def one_way(source, target, mine):
        data, text, open_ = b"", b"", False
        while chunk := source.recv(1 << 16):
            data += chunk
            if not open_:
                if b"\r\n\r\n" not in data: continue
                head, data = data.split(b"\r\n\r\n", 1)
                if any(b"extensions" in line.lower() for line in head.split(b"\r\n")): note("(extensions!)", head.decode())
                target.sendall(head + b"\r\n\r\n")
                open_ = True
            done, data = frames(data)
            for whole, final, op, body in done:
                with lock: target.sendall(whole)
                if op in (0, 1):
                    text += body
                    if final:
                        message, text = json.loads(text), b""
                        (sent if mine else received)(message)
        target.close()

    def sent(message):
        method = message.get("method")
        if method and method not in ("initialize", "initialized") and not QUIET.search(method):
            note("terminal ->", {method: {key: value for key, value in (message.get("params") or {}).items()
                                 if value is not None and key in ("cwd", "threadId", "approvalPolicy", "sandbox", "input", "turnId")}})
        elif "result" in message: note("terminal -> answer", message)

    def received(message):
        method = message.get("method", "")
        if not method or QUIET.search(method): return
        params = message.get("params") or {}
        thread = params.get("thread") or {}
        if thread.get("ephemeral"): hidden.add(thread["id"])
        # Codex writes the title in a hidden chat of its own.
        if (params.get("threadId") or thread.get("id")) in hidden: return
        seen.append(method)
        note("server ->" + (" ASKS" if "id" in message else ""), {method: params})
        if "id" in message:
            asked.append(message)
            if case in ("allow", "deny"):
                def answer():
                    time.sleep(1.5)
                    note("(we answer on the terminal's connection)")
                    reply = {"id": message["id"], "result": {"decision": "accept" if case == "allow" else "decline"}}
                    with lock: server.sendall(client_frame(reply))
                threading.Thread(target=answer).start()

    threading.Thread(target=one_way, args=(client, server, True), daemon=True).start()
    threading.Thread(target=one_way, args=(server, client, False), daemon=True).start()


env = {key: value for key, value in os.environ.items() if not key.startswith(("CLAUDE", "CODEX"))} | {"TERM": "xterm-256color", "CODEX_HOME": work + "/home"}
os.mkdir(work + "/home")
model = fake_model.start(work + "/home", folder)
server = subprocess.Popen(["codex", "app-server", "--listen", "unix://" + SERVER], cwd="/", env=env,
                          stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while not os.path.exists(SERVER): time.sleep(0.05)
note("(server ready)")
listener = socket.socket(socket.AF_UNIX); listener.bind(RELAY); listener.listen()
def accept():
    while True: relay(listener.accept()[0])
threading.Thread(target=accept, daemon=True).start()

prompt = {"interrupt": "SLOW", "question": "ASK", "new": "one"}.get(
    case, "RUN sleep 5; touch probe.txt")
pid, terminal = pty.fork()
if pid == 0:
    os.chdir(folder)
    os.execvpe("codex", ["codex", "--remote", "unix://" + RELAY, "-C", folder, "--", prompt], env)
fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 100, 0, 0))
screen, titles = b"", []


def read(seconds, until=lambda: False):
    global screen
    end = time.time() + seconds
    while time.time() < end and not until():
        if select.select([terminal], [], [], 0.1)[0]:
            try: chunk = os.read(terminal, 65536)
            except OSError: break
            screen += chunk
            if b"\x1b[6n" in chunk: os.write(terminal, b"\x1b[1;1R")
            if b"\x1b[c" in chunk: os.write(terminal, b"\x1b[?62;c")
            for title in re.findall(rb"\x1b\]0;(.*?)(?:\x07|\x1b\\)", chunk):
                if title not in titles: titles.append(title)


def text(limit):
    out = re.sub(rb"\x1b\[[0-9;]*H", b"\n", re.sub(rb"\x1b\[\d*C", b" ", screen))
    out = re.sub(rb"\x1b\[[0-9;?<>=]*[a-zA-Z]|\x1b\].*?(\x07|\x1b\\)|\x1b[=>()78M][0-9A-Z]?", b"", out).decode("utf8", "replace")
    return "\n".join(line.strip() for line in re.split(r"[\r\n]+", out) if line.strip())[-limit:]


def press(keys): note("(pressed)", repr(keys)); os.write(terminal, keys)


try:
    read(7, lambda: "turn/started" in seen)
    if "turn/started" not in seen: print("SCREEN:", text(500)); press(b"\r"); read(8, lambda: "turn/started" in seen)
    if case == "interrupt": read(5); press(b"\x1b")
    elif case == "new":
        read(15, lambda: "turn/completed" in seen); read(1); os.write(terminal, b"/new"); read(1); press(b"\r"); read(3)
        os.write(terminal, b"two"); read(1); press(b"\r"); seen.clear()
    else:
        read(25, lambda: asked)
        if case in ("yes", "no", "escape", "question"):
            read(2); print("SCREEN:", text(420)); press({"yes": b"y", "no": b"n", "escape": b"\x1b", "question": b"\r"}[case])
    read(16, lambda: "turn/completed" in seen); read(0.6)
    print("file made:", os.path.exists(folder + "/probe.txt"), "| titles:", [title.decode("utf8", "replace") for title in titles[:6]])
    memory = subprocess.run(["ps", "-o", "rss=", "-p", f"{pid},{server.pid}"], capture_output=True, text=True).stdout.split()
    print("MB terminal, server:", [int(size) // 1024 for size in memory])
    if case in ("allow", "deny"): print("SCREEN:", text(420))
finally:
    for each in (pid, server.pid):
        try: os.kill(each, signal.SIGKILL)
        except ProcessLookupError: pass
    print("model tools:", model.tools)
