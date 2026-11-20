"""Observe actual interactive engine input over real OpenSSH with both SDKs."""
from functools import partial
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from queue import Empty, Queue
from threading import Thread
from time import monotonic, sleep
from urllib.parse import urlsplit
import json
import os
import re
import sys
import uuid

import smoke_machine_ssh as ssh
from smoke_machine_operator import LAUNCH, extension_query
from smoke_machine_operator_project_exec_a import run_fixture
from native_ws import WebSocket

TASK = "isolated operator exec fixture"
NOTICE = "and carry out the additional instruction."
REGISTRATION = re.compile(r"remote_work from MCP server (sodashitsu_remote_[0-9a-f]{24})\b")
READY = "SODA_LOCAL_FIXTURE_RESPONSE"
DEFERRED_WAIT = 17
CODEX_STOP_WAIT = 2


def stream(request, engine):
    if engine == "claude":
        return [
            dict(type="message_start", message=dict(
                id="msg_fixture", type="message", role="assistant", content=[],
                model=request["model"], stop_reason=None, stop_sequence=None,
                usage=dict(input_tokens=4, output_tokens=0))),
            dict(type="content_block_start", index=0, content_block=dict(type="text", text="")),
            dict(type="content_block_delta", index=0, delta=dict(type="text_delta", text=READY)),
            dict(type="content_block_stop", index=0),
            dict(type="message_delta", delta=dict(stop_reason="end_turn", stop_sequence=None),
                 usage=dict(output_tokens=2)),
            dict(type="message_stop"),
        ]
    item = dict(type="message", id="msg_fixture", role="assistant", status="completed",
                content=[dict(type="output_text", text=READY, annotations=[])])
    return [
        dict(type="response.created", response=dict(id="resp_fixture")),
        dict(type="response.output_item.added", output_index=0, item=item),
        dict(type="response.output_text.delta", output_index=0, content_index=0,
             item_id="msg_fixture", delta=READY),
        dict(type="response.output_item.done", output_index=0, item=item),
        dict(type="response.completed", response=dict(id="resp_fixture", status="completed",
             output=[item], usage=dict(input_tokens=4, output_tokens=2, total_tokens=6,
             input_tokens_details=dict(cached_tokens=0), output_tokens_details=dict(reasoning_tokens=0)))),
    ]


WRAPPER = r'''
import json
import os
from pathlib import Path
import select
import shlex
import subprocess
import sys
import tomllib
from time import monotonic
from uuid import UUID

assert os.isatty(0) and os.isatty(1)
if SCREEN_ONLY:
    # Keep these test processes within the observation thread budget on high-core hosts.
    os.sched_setaffinity(0, sorted(os.sched_getaffinity(0))[:4])
pane = str(UUID(os.environ["SODA_PANE_ID"]))
home = Path(FIXTURE_HOME) / pane
home.mkdir(mode=0o700)
cwd = os.getcwd()
url = MODEL + "/" + pane
env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home), TMPDIR=str(home),
           PATH="/usr/bin:/bin", TERM="xterm-256color", LANG="C.UTF-8",
           HTTPS_PROXY="http://127.0.0.1:1", HTTP_PROXY="http://127.0.0.1:1",
           ALL_PROXY="http://127.0.0.1:1", NO_PROXY="127.0.0.1,localhost")
assert not ({"SODA_SESSION", "SODA_TOKEN"} & env.keys())
options = sys.argv[1:]
if ENGINE == "codex":
    servers = tomllib.loads(options[options.index("-c") + 1])["mcp_servers"]
    data = home / "codex"
    data.mkdir(mode=0o700)
    env.update(CODEX_HOME=str(data), SODA_FIXTURE_MODEL_TOKEN="isolated")
    (data / "config.toml").write_text(
        'model = "gpt-5"\nmodel_provider = "fixture"\ncheck_for_update_on_startup = false\n'
        '[analytics]\nenabled = false\n[model_providers.fixture]\nname = "Fixture"\n'
        f'base_url = "{url}/v1"\nwire_api = "responses"\nenv_key = "SODA_FIXTURE_MODEL_TOKEN"\n'
        f'[projects.{json.dumps(cwd)}]\ntrust_level = "trusted"\n'
    )
    if CODEX_STOP:
        runner = home / "codex-report"
        log = home / "hooks.ndjson"
        runner.write_text("#!/usr/bin/python3\n" + f"LOG = {str(log)!r}\n" + """
import json, os, stat, sys
assert stat.S_ISFIFO(os.fstat(0).st_mode)
payload = sys.stdin.buffer.read(128 * 1024 + 1)
assert len(payload) <= 128 * 1024
event = json.loads(payload)
fields = {name: event[name] for name in ("hook_event_name", "session_id", "turn_id", "stop_hook_active")
          if name in event}
if event["hook_event_name"] == "Stop":
    print("{}")
with open(LOG, "a") as log:
    log.write(json.dumps(fields) + "\\n")
""")
        runner.chmod(0o700)
        hooks = data / "hooks.json"
        report = shlex.quote(SODACTL) + " agent report-hook --engine codex"
        stop_stdout = shlex.quote(str(home / "codex-stop-stdout"))
        stop_report = f"( {report}; printf '{{}}\\n' ) | /usr/bin/tee {stop_stdout}"
        commands = {event: [stop_report if event == "Stop" else report, str(runner)]
                    for event in ("SessionStart", "UserPromptSubmit", "Stop", "SessionEnd")}
        hooks.write_text(json.dumps({"hooks": {
            event: [{"hooks": [{"type":"command", "command": value} for value in handlers]}]
            for event, handlers in commands.items()
        }}))

        def configured_hooks():
            with subprocess.Popen([BINARY, "app-server"], env=env, cwd=cwd,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as proc:
                pending = bytearray()

                def exchange(method, params=None, request_id=None):
                    request = {"method": method}
                    if params is not None:
                        request["params"] = params
                    if request_id is not None:
                        request["id"] = request_id
                    proc.stdin.write((json.dumps(request) + "\n").encode())
                    proc.stdin.flush()
                    if request_id is None:
                        return
                    deadline = monotonic() + 5
                    while monotonic() < deadline:
                        if b"\n" in pending:
                            line, _, rest = pending.partition(b"\n")
                            pending[:] = rest
                            response = json.loads(line)
                            if response.get("id") == request_id:
                                return response["result"]
                            continue
                        if not select.select([proc.stdout], [], [], max(0, deadline - monotonic()))[0]:
                            break
                        data = os.read(proc.stdout.fileno(), 4096)
                        if not data:
                            break
                        pending.extend(data)
                        assert len(pending) <= 128 * 1024
                    raise TimeoutError(method)
                try:
                    exchange("initialize", {"clientInfo":{"name":"sodashitsu-private-smoke","version":"1.0.0"}}, 0)
                    exchange("initialized")
                    return exchange("hooks/list", {"cwds":[cwd]}, 1)["data"][0]["hooks"]
                finally:
                    proc.terminate()

        entries = configured_hooks()
        assert len(entries) == sum(map(len, commands.values()))
        expected = {command for handlers in commands.values() for command in handlers}
        assert all(item["sourcePath"] == str(hooks) and item["command"] in expected
                   and item["trustStatus"] == "untrusted" for item in entries)
        with (data / "config.toml").open("a") as config:
            for item in entries:
                config.write(f'\n[hooks.state.{json.dumps(item["key"])}]\n'
                             f'trusted_hash = {json.dumps(item["currentHash"])}\n')
        trusted = configured_hooks()
        assert len(trusted) == len(entries) and all(item["trustStatus"] == "trusted" for item in trusted)
        (home / "hook-version").write_text(subprocess.check_output([BINARY, "--version"], env=env, text=True).strip())
else:
    servers = json.loads(options[options.index("--mcp-config") + 1])["mcpServers"]
    env.update(ANTHROPIC_BASE_URL=url, ANTHROPIC_API_KEY="isolated",
               CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1",
               ENABLE_CLAUDEAI_MCP_SERVERS="false", CLAUDE_CODE_MAX_RETRIES="0")
    (home / ".claude.json").write_text(json.dumps({
        "hasCompletedOnboarding": True, "numStartups": 10,
        "projects": {cwd: {"hasTrustDialogAccepted": True}},
        "customApiKeyResponses": {"approved": ["isolated"]},
    }))
if ENGINE == "claude" and not SCREEN_ONLY:
    settings = home / ".claude"
    settings.mkdir(mode=0o700)
    runner = home / "hook.sh"
    runner.write_text("#!/bin/sh\n/bin/cat > " + shlex.quote(str(home / "hook.tmp")) +
        "\n/bin/cat " + shlex.quote(str(home / "hook.tmp")) + " >> " +
        shlex.quote(str(home / "hooks.ndjson")) + "\nprintf '\\n' >> " +
        shlex.quote(str(home / "hooks.ndjson")) + "\n" +
        "/bin/cat " + shlex.quote(str(home / "hook.tmp")) + " | " +
        shlex.quote(SODACTL) + " agent report-hook --engine claude\n")
    runner.chmod(0o700)
    command = {"type": "command", "command": str(runner)}
    hooks = {"hooks": [command]}
    (settings / "settings.json").write_text(json.dumps({"hooks": {
        "SessionStart": [dict(hooks, matcher="startup")],
        "Notification": [dict(hooks, matcher="idle_prompt")],
        "UserPromptSubmit": [hooks], "SessionEnd": [hooks],
    }}))
registration, = servers
(home / "run.json").write_text(json.dumps({
    "pid": os.getpid(), "run": env["SODA_PANE_RUN_ID"], "registration": registration,
}))
os.execve(BINARY, [BINARY, *options], env)
'''


def install(engine, binary, model, root, sodactl, *, screen_only, codex_stop):
    home = root / "isolated-model-input"
    home.mkdir(mode=0o700)
    engine_path = root / "bin" / engine
    bindings = dict(ENGINE=engine, BINARY=binary, MODEL=model, FIXTURE_HOME=str(home),
                    SODACTL=sodactl, SCREEN_ONLY=screen_only, CODEX_STOP=codex_stop)
    engine_path.write_text("#!/usr/bin/python3\n" + "".join(
        f"{key} = {value!r}\n" for key, value in bindings.items()) + WRAPPER)
    engine_path.chmod(0o700)


def terminal_has(aurl, owner, location, text):
    pane, run = location["pane_id"], location["run_id"]
    code, _, detail = ssh.http(aurl, "GET", f"/api/v1/panes/{pane}", cookie=owner)
    assert code == 200 and detail["run_id"] == run
    return any(text in line for line in detail["terminal"]["screen"])


def hook_events(path):
    if not path.exists():
        return []
    # The last write can still be in progress while the engine is running.
    return [json.loads(line) for line in path.read_text().split("\n")[:-1] if line]


def official_waits(path, engine):
    entries = hook_events(path)
    if engine == "claude":
        return [entry for entry in entries if entry.get("notification_type") == "idle_prompt"]
    return [entry for entry in entries if entry["hook_event_name"] == "Stop"
            and entry.get("stop_hook_active") is False]


def wait_for_official_input(engine, aurl, owner, root, locations):
    notified = {}
    for _, location in locations:
        ssh.until(lambda: terminal_has(aurl, owner, location, READY), 8)
    for sdk, location in locations:
        pane = location["pane_id"]
        folder = root / "isolated-model-input" / pane
        path = folder / "hooks.ndjson"
        ssh.until(lambda: official_waits(path, engine), 76 if engine == "claude" else 12)
        event, = official_waits(path, engine)
        assert event["session_id"]
        if engine == "codex":
            submission, = [item for item in hook_events(path) if item["hook_event_name"] == "UserPromptSubmit"]
            assert event["turn_id"] == submission["turn_id"] and event["session_id"] == submission["session_id"]
            stdout = folder / "codex-stop-stdout"
            ssh.until(lambda: stdout.exists() and stdout.read_text() == "{}\n", 3)
            print(json.dumps({"sdk": sdk, "codex": (folder / "hook-version").read_text(),
                              "matching_official_turn": True, "trusted_stop_stdout": {}}), flush=True)
        notified[pane] = (monotonic(), event["session_id"])
    wait = DEFERRED_WAIT if engine == "claude" else CODEX_STOP_WAIT
    sleep(max(0, max(seen for seen, _ in notified.values()) + wait - monotonic()))
    return notified

def observe_screens(engine, aurl, owner, screen, locations):
    def current_state(payload, idle):
        last = None
        for _ in range(16):
            code, _, last = ssh.http(aurl, "POST", "/api/v1/agents/observe", payload, owner)
            assert code in (200, 429), code
            if code == 200 and last["status"] == "observed" and (agent := last.get("agent")):
                assert {key: last[key] for key in payload} == payload
                assert agent["kind"] == engine
                if idle and agent["state"] == "idle" and agent["evidence"] == "screen_idle":
                    return
                if not idle and agent["state"] != "idle" and agent["evidence"] != "screen_idle":
                    return
            sleep(.35)
        raise AssertionError(f"expected idle={idle} in the current observed {engine}: {last}")

    for sdk, location in locations:
        payload = {key: location[key] for key in ("workspace_id", "pane_id", "run_id")}
        code, _, report = ssh.http(aurl, "POST", "/api/v1/agents/reported", payload, owner)
        assert code == 200 and report["status"] == "unreported"
        assert {key: report[key] for key in payload} == payload
        pane, run = payload["pane_id"], payload["run_id"]

        ssh.until(lambda: terminal_has(aurl, owner, location, READY), 8)
        current_state(payload, idle=True)
        draft = f"private unsent draft from {sdk}"
        assert screen.input(pane, run, draft.encode())["accepted_bytes"] == len(draft)
        ssh.until(lambda: terminal_has(aurl, owner, location, draft), 4)
        current_state(payload, idle=False)
        print(json.dumps({"engine": engine, "sdk": sdk, "actual_idle_screen": True,
                          "typed_draft_suppresses_idle": True, "waiting_report": "unreported"}))


def require_no_model_input(hits, reason, seconds=2):
    try:
        hits.get(timeout=seconds)
    except Empty:
        return
    raise AssertionError(reason)


def check(engine, hits, aurl, atoken, astate, peer, workspace, rows, cwd, *, screen_only, deferred, codex_stop, scenario=None):
    started = monotonic()
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, second_owner, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    locations = []
    screen = WebSocket(aurl, owner.split("=", 1)[1])
    try:
        headers = {"Soda-Connection-Id": screen.connection}
        for sdk in ("rust", "node"):
            row = rows[sdk][0]
            assert row["kind"] == engine
            operation = str(uuid.uuid4())
            status, _, _ = ssh.http(aurl, "POST", LAUNCH, dict(
                action="launch", operation_id=operation, request_id=row["request_id"],
                scope_id=scope, connection_id=connection, workspace_id=workspace,
            ), owner, headers)
            assert status == 202
            def confirmed():
                code, _, result = ssh.http(aurl, "POST", LAUNCH,
                                           dict(action="status", operation_id=operation), owner, headers)
                assert code == 200 and result["state"] not in ("failed", "unknown"), result
                if result["state"] != "launched":
                    return False
                locations.append((sdk, result["location"]))
                return True
            ssh.until(confirmed)
        observed = {}
        expected = {location["pane_id"]: (sdk, location["run_id"]) for sdk, location in locations}
        root = cwd.parent.parent
        for _ in locations:
            pane, text = hits.get(timeout=15)
            assert pane in expected and pane not in observed
            assert text.endswith(TASK) and text.count(TASK) == 1, "initial fixed-B instruction must appear once"
            registrations = REGISTRATION.findall(text)
            assert len(registrations) == 1, "initial guide must identify one assigned MCP registration"
            observed[pane] = registrations[0]
            sdk, run = expected[pane]
            marker = root / "isolated-model-input" / pane / "run.json"
            start = json.loads(marker.read_text())
            assert start["run"] == run and ssh.process_start(start["pid"]) is not None
            assert observed[pane] == start["registration"], "initial guide must name the configured MCP"
            print(json.dumps({"engine": engine, "sdk": sdk, "actual_initial_model_input": True}))
        assert len(set(observed.values())) == len(locations)
        if scenario is not None:
            scenario(engine, hits, aurl, atoken, owner, second_owner, root, locations)
            return
        if screen_only:
            observe_screens(engine, aurl, owner, screen, locations)
            require_no_model_input(hits, "a draft was submitted to the model")
            return
        if engine != "claude" and not codex_stop:
            return
        wait = DEFERRED_WAIT if deferred else CODEX_STOP_WAIT if codex_stop else 0
        notified = wait_for_official_input(engine, aurl, owner, root, locations) if wait else {}
        queued = {}
        for sdk, location in locations:
            row = rows[sdk][0]
            ssh.until(lambda: extension_query(root, sdk, row["request_id"])[0]["state"] == "launched")
            filename = "actual-followup-" + sdk + ".md"
            text = "The private follow-up for " + sdk + "\n"
            (cwd.parent / filename).write_text(text)
            target = {key: row[key] for key in ("pane_id", "instance_id", "request_id")}
            if wait:
                seen, _ = notified[location["pane_id"]]
                delay = monotonic() - seen
                assert delay >= wait and monotonic() - started < 600
                print(json.dumps({"sdk": sdk, "official_idle_wait_seconds": round(delay, 3)}), flush=True)
            reply, = extension_query(root, sdk, json.dumps(dict(target, action="prompt", task_file=filename)))
            assert reply["state"] == "queued", reply
            queued[location["pane_id"]] = (sdk, filename, reply["instruction_id"], text, target)
        delivered = set()
        while set(queued) != delivered:
            try:
                pane, model_input = hits.get(timeout=12 if wait else 79)
            except Empty:
                for expected_pane, (sdk, _filename, instruction, _body, target) in queued.items():
                    receipt, = extension_query(root, sdk, json.dumps(dict(
                        target, action="prompt_status", instruction_id=instruction,
                    )))
                    log = root / "isolated-model-input" / expected_pane / "hooks.ndjson"
                    messages = [event["hook_event_name"] for event in hook_events(log)]
                    print(json.dumps({"sdk": sdk, "followup_state": receipt, "hook_events": messages}), flush=True)
                raise
            assert pane in queued and NOTICE in model_input, "unexpected user input after startup"
            sdk, filename, instruction, body, target = queued[pane]
            assert pane not in delivered
            name = ".soda-prompts/" + instruction + ".md"
            assert model_input == f"Read {name} {NOTICE}"
            assert body not in model_input
            saved = astate / "machine-work" / peer.instance / workspace / name
            assert saved.read_text() == body
            hook_path = root / "isolated-model-input" / pane / "hooks.ndjson"
            events = hook_events(hook_path)
            wait_event = "Stop" if codex_stop else "Notification"
            wait_and_submit = [
                event["hook_event_name"] for event in events
                if event["hook_event_name"] in ("SessionStart", "UserPromptSubmit")
                or event in official_waits(hook_path, engine)
            ]
            assert wait_and_submit[:4] == [
                "SessionStart", "UserPromptSubmit", wait_event, "UserPromptSubmit",
            ], wait_and_submit
            if wait:
                _, session = notified[pane]
                assert [event["session_id"] for event in events
                        if event["hook_event_name"] == "UserPromptSubmit"] == [session, session]

            def sent():
                receipt, = extension_query(root, sdk, json.dumps(dict(
                    target, action="prompt_status", instruction_id=instruction,
                )))
                assert receipt["state"] in ("queued", "delivering", "sent"), receipt
                assert receipt["instruction_id"] == instruction
                return receipt["state"] == "sent"

            ssh.until(sent, 5)
            repeat, = extension_query(root, sdk, json.dumps(dict(
                target, action="prompt", task_file=filename,
            )))
            assert repeat["state"] == "sent" and repeat["instruction_id"] == instruction
            delivered.add(pane)
            print(json.dumps({"engine": engine, "sdk": sdk, "actual_followup_model_input": True}))

        require_no_model_input(hits, "unexpected repeated model input", 4 if wait else 2)
        if codex_stop:
            sdk, location = locations[0]
            pane, run = location["pane_id"], location["run_id"]
            path = root / "isolated-model-input" / pane / "hooks.ndjson"
            ssh.until(lambda: len(official_waits(path, engine)) >= 2, 12)
            draft = "private unsent Codex draft"
            assert screen.input(pane, run, draft.encode())["accepted_bytes"] == len(draft)
            ssh.until(lambda: terminal_has(aurl, owner, location, draft), 4)
            name = "queued-behind-codex-draft.md"
            (cwd.parent / name).write_text("Wait until a new turn.\n")
            row = rows[sdk][0]
            target = {key: row[key] for key in ("pane_id", "instance_id", "request_id")}
            queued_draft, = extension_query(root, sdk, json.dumps(dict(target, action="prompt", task_file=name)))
            assert queued_draft["state"] == "queued"
            require_no_model_input(hits, "a candidate displaced manual Codex input", 4)
            state, = extension_query(root, sdk, json.dumps(dict(
                target, action="prompt_status", instruction_id=queued_draft["instruction_id"],
            )))
            assert state == queued_draft
            print(json.dumps({"sdk": sdk, "manual_draft_kept_prompt_queued": True}))
    finally:
        screen.close()


def latest_user_text(request):
    inputs = request.get("input", request.get("messages"))
    if not isinstance(inputs, list):
        return ""
    for message in reversed(inputs):
        if not isinstance(message, dict) or message.get("role") != "user":
            continue
        content = message.get("content")
        if isinstance(content, str):
            return content
        if isinstance(content, list):
            return "\n".join(part["text"] for part in content
                             if isinstance(part, dict) and isinstance(part.get("text"), str))
    return ""


def run(engine, binary, arguments, *, screen_only, deferred, codex_stop, scenario=None):
    hits = Queue()
    class Endpoint(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_error(404)
        def do_POST(self):
            route = urlsplit(self.path).path.strip("/").split("/")
            if route[-1] not in ("messages", "responses") or len(route) != 3:
                self.send_error(404)
                return
            pane = str(uuid.UUID(route[0]))
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            model_input = latest_user_text(request)
            if model_input:
                hits.put((pane, model_input))
            body = "".join(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n"
                           for event in stream(request, engine)).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        def log_message(self, *_):
            pass
    with ThreadingHTTPServer(("127.0.0.1", 0), Endpoint) as endpoint:
        worker = Thread(target=endpoint.serve_forever, daemon=True)
        worker.start()
        try:
            host = f"http://127.0.0.1:{endpoint.server_port}"
            run_fixture(partial(check, engine, hits, screen_only=screen_only, deferred=deferred,
                                codex_stop=codex_stop, scenario=scenario),
                        arguments=arguments,
                        install=partial(install, engine, binary, host, screen_only=screen_only, codex_stop=codex_stop),
                        engine=engine)
        finally:
            endpoint.shutdown()
            worker.join()


if __name__ == "__main__":
    args = sys.argv[1:]
    screen_only = args[0] == "--observe-screen"
    deferred = args[0] == "--deferred-claude"
    codex_stop = args[0] == "--codex-stop"
    if screen_only or deferred or codex_stop:
        args = args[1:]
    assert not deferred or args[0] == "claude"
    assert not codex_stop or args[0] == "codex"
    run(args[0], args[1], args[2:], screen_only=screen_only, deferred=deferred, codex_stop=codex_stop)
