"""A stand-in for the model behind Codex, so the real Codex program can be tested without using any plan.

It answers by keywords in the latest message:
  "RUN <command>"  asks to run the command with full access, which makes Codex ask the user
  "ASK"            asks the user a question
  "SLOW"           writes for a long time
  anything else    replies "Done."
"""
import http.server, json, re, threading, time


class Model(http.server.BaseHTTPRequestHandler):
    tools = None

    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_response(404); self.send_header("Content-Length", "0"); self.end_headers()

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        names = [tool.get("name") or tool["type"] for tool in request.get("tools", [])]
        if len(names) > 1:
            Model.tools = names
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.end_headers()
        last = request["input"][-1]
        text = json.dumps(last.get("content", "")) if last.get("role") == "user" else ""
        self.event("response.created", response={"id": "r"})
        command = re.search(r"RUN ([^\"\\]+)", text)
        if command and "exec_command" in names:
            self.call("exec_command", cmd=command[1], sandbox_permissions="require_escalated",
                      justification="May I run this test command?")
        elif command and "shell_command" in names:
            self.call("shell_command", command=command[1], sandbox_permissions="require_escalated",
                      justification="May I run this test command?")
        elif "ASK" in text and "request_user_input" in names:
            options = [{"label": "Tea", "description": "Hot leaves"}, {"label": "Coffee", "description": "Hot beans"}]
            self.call("request_user_input",
                      questions=[{"id": "drink", "header": "Drink", "question": "Tea or coffee?", "options": options}])
        elif "SLOW" in text:
            for _ in range(60):
                self.event("response.output_text.delta", item_id="m", output_index=0, content_index=0, delta="word ")
                time.sleep(0.3)
            self.say("Slow answer.")
        else:
            self.say("Done.\nWith a second line.")
        usage = {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2, "input_tokens_details": None,
                 "output_tokens_details": None}
        self.event("response.completed", response={"id": "r", "usage": usage})

    def event(self, kind, **data):
        self.wfile.write(f"event: {kind}\ndata: {json.dumps({'type': kind, **data})}\n\n".encode())
        self.wfile.flush()

    def call(self, name, **arguments):
        self.event("response.output_item.done", output_index=0, item={
            "type": "function_call", "name": name, "arguments": json.dumps(arguments), "call_id": f"c{time.time()}"})

    def say(self, text):
        self.event("response.output_item.done", output_index=0, item={
            "type": "message", "role": "assistant", "id": "m", "content": [{"type": "output_text", "text": text}]})

    def handle(self):
        try:
            super().handle()
        except (BrokenPipeError, ConnectionResetError):
            pass


def start(home, *folders):
    """Starts the stand-in and writes a Codex settings folder that uses it."""
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    trusted = "".join(f'[projects."{folder}"]\ntrust_level = "trusted"\n' for folder in folders)
    with open(home + "/config.toml", "w") as file:
        file.write(f'model = "gpt-5"\nmodel_provider = "fake"\ncheck_for_update_on_startup = false\n'
                   f'approval_policy = "on-request"\nsandbox_mode = "read-only"\n'
                   f'[model_providers.fake]\nname = "Fake"\nbase_url = "http://127.0.0.1:{server.server_port}/v1"\n'
                   f'wire_api = "responses"\n{trusted}')
    return Model
