"""A live extension for the local operator request HTTP test."""
import json
import select
import sys
from pathlib import Path


root = Path(__file__).parent
engine = sys.argv[1]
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
        if pane["content"]["kind"] != "app":
            continue
        request = call("task.operator_request", {
            "pane_id": pane["id"],
            "instance_id": pane["content"]["binding"]["id"],
            "kind": engine,
            "task_file": "task.md",
        })
        requests.append(request)
    (root / "requests.new").write_text(json.dumps(requests))
    (root / "requests.new").replace(root / "requests.json")
except (AssertionError, EOFError, KeyError, RuntimeError) as error:
    # Never print the initial transport, permission data or the instruction.
    (root / "fixture-failed").write_text(type(error).__name__)

if engine == "claude" or sys.argv[2:] == ["shared-origin"]:
    command = root / "prompt.request"
    response = root / "prompt-response.json"
    while True:
        if select.select([sys.stdin], [], [], .025)[0] and not sys.stdin.readline():
            break
        try:
            request = json.loads(command.read_text())
        except FileNotFoundError:
            continue
        command.unlink()
        try:
            result = call(request["method"], request["params"])
        except RuntimeError as error:
            result = {"error": str(error)}
        output = response.with_suffix(".new")
        output.write_text(json.dumps(result))
        output.replace(response)
else:
    for line in sys.stdin:
        pass
