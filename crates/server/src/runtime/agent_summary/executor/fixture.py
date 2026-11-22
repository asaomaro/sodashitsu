#!/usr/bin/python3
"""Controlled Claude and Codex CLI behavior for the native summary runner tests."""
import json
import os
import pathlib
import subprocess
import sys
import time

root = pathlib.Path(__file__).parent
mode = (root / "mode").read_text()
args = sys.argv[1:]
if "--input-format" in args and args[args.index("--input-format") + 1] == "stream-json":
    request = json.loads(sys.stdin.readline())
    assert request["request"] == {"subtype": "initialize"}
    with (root / "model-queries").open("a") as recorded:
        recorded.write("initialize\n")
    print(json.dumps({
        "type": "control_response",
        "response": {
            "request_id": request["request_id"], "subtype": "success",
            "response": {"models": [{
                "value": f"fixture-model-{root.name}", "displayName": f"Model {root.name}",
                "supportsEffort": True, "supportedEffortLevels": ["medium"],
            }]},
        },
    }), flush=True)
    sys.exit(0)

markers = sorted(name for name in os.environ if (
    name.startswith(("SODA_", "SODACTL_"))
    or name in ("CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID")
))
with (root / "invocations").open("a") as collected:
    collected.write(json.dumps({
        "args": args, "prompt": sys.stdin.buffer.read().decode(),
        "cwd": os.getcwd(), "markers": markers, "codex_home": os.environ.get("CODEX_HOME"),
    }) + "\n")

if mode == "hang":
    child = subprocess.Popen(["/bin/sleep", "300"])
    temporary = root / "processes.tmp"
    temporary.write_text(json.dumps([os.getpid(), child.pid]))
    temporary.rename(root / "processes")
    child.wait()
    sys.exit(3)

if mode == "wait-for-release":
    while not (root / "release").exists():
        time.sleep(0.02)

text = "要約結果"
if mode in ("numbered", "numbered-origin"):
    number = len((root / "invocations").read_text().splitlines())
    text = f"要約結果 {number}" if mode == "numbered" else f"要約結果 {root.name} {number}"

if mode in ("denied", "unsupported"):
    sys.stderr.write(("prefix" * 5000) + "SUMMARY-SECRET-FIXTURE")
    if mode == "unsupported":
        sys.stderr.write(" model fixture does not exist")
    sys.exit(3)

if pathlib.Path(__file__).name == "claude":
    flag = "--resume" if "--resume" in args else "--session-id"
    session = args[args.index(flag) + 1]
    payload = {"result": text, "session_id": session, "is_error": False}
    if mode == "large-success":
        payload["result"] = "x" * (120 * 1024)
    if mode == "wrong-session":
        payload["session_id"] = "another-session"
    if mode in ("exact-output", "excess-output"):
        payload["padding"] = ""
        size = 512 * 1024 + (mode == "excess-output")
        padding = size - len(json.dumps(payload).encode())
        payload["padding"] = "x" * padding
    sys.stdout.buffer.write(json.dumps(payload).encode())
else:
    session = args[args.index("resume") + 1] if "resume" in args else (
        f"fixture-summary-{number}" if mode == "numbered" else "dc1970d1-611e-4e63-8ef3-a9bd536788fc"
    )
    path = pathlib.Path(args[args.index("--output-last-message") + 1])
    if mode == "output-symlink":
        path.symlink_to(root / "mode")
    else:
        path.write_text(text)
    print(json.dumps({"type": "thread.started", "thread_id": session}))
    if mode == "failed-terminal":
        print(json.dumps({"type": "turn.failed"}))
    elif mode == "broken-terminal":
        print("{\"type\":\"turn.completed")
    elif mode != "no-terminal":
        print(json.dumps({"type": "turn.completed", "usage": {}}))
