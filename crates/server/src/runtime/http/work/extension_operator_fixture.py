"""A live extension for the local operator request HTTP test."""
import json
import sys
from pathlib import Path


root = Path(__file__).parent
number = 0


def read():
    line = sys.stdin.readline()
    if not line:
        raise EOFError()
    return json.loads(line)


def call(method, params=None):
    global number
    number += 1
    request = {"id": number, "method": method}
    if params is not None:
        request["params"] = params
    print(json.dumps(request), flush=True)
    while True:
        reply = read()
        if reply.get("type") == "ext.result" and reply.get("id") == number:
            if not reply["ok"]:
                raise RuntimeError(reply["error"]["code"])
            return reply["result"]


try:
    hello = read()
    assert hello["type"] == "ext.hello"
    assert {"task.operator_request", "task.operator_status", "task.operator_cancel"}.issubset(hello["methods"])
    requests = []
    for pane in call("ext.panes"):
        if pane["content"]["kind"] == "app":
            request = call("task.operator_request", {
                "pane_id": pane["id"],
                "instance_id": pane["content"]["binding"]["id"],
                "kind": "codex",
                "task_file": "task.md",
            })
            requests.append(request)
    (root / "requests.new").write_text(json.dumps(requests))
    (root / "requests.new").replace(root / "requests.json")
except (AssertionError, EOFError, KeyError, RuntimeError) as error:
    # Never print the initial transport, permission data or the instruction.
    (root / "fixture-failed").write_text(type(error).__name__)

for line in sys.stdin:
    pass
