"""Observe native single-choice questions with isolated real inner and outer PTYs."""
from contextlib import ExitStack
import itertools
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

from smoke_agent_extra_detection import output, with_socket
from smoke_terminal_cycle import QUIT, edit, stop
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import restored
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import inner_sockets, received, started, wait_tty_input_drained
from smoke_terminal_viewer import fixture, login, resize, suspended_output
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane


CLEAR = b"\x1b[2J"
EARLY = b"\rTYPO\x1b[200~1\rPASTE\x1b[201~"
CANCELLED = {"status": "cancelled", "reason": "screen_cancelled"}
ANSWERED = {"status": "answered", "answers": {"pick": "two"}}
BACKGROUND = b"background draw"
UPDATED = b"FRESH_BACKGROUND"
BACKGROUND_PAINT = b"\x1b[2;1H" + UPDATED


def questions(cli, author, target, project):
    sequence = itertools.count(1)

    def submit(title, *, timeout=6000, rich=False, long=False, full=False, count=2):
        source = project / f"question-{next(sequence)}.json"
        result = source.with_suffix(".result")
        options = [{"value": "one", "label": "first"}, {"value": "two", "label": "second"}]
        if count == 1:
            options = options[:1]
        elif count == 9:
            options = [{"value": f"v{i}", "label": f"choice{i}"} for i in range(1, 10)]
        if long:
            options[1]["label"] = "長い選択肢" * 9 + " CHOICE_END"
        question = {"id": "pick", "label": "Choose a value", "required": True,
                    "type": "single", "help": "Question hint", "options": options}
        form = {"title": title, "intro": "Intro text", "questions": [question]}
        if rich:
            form["questions"].append({"id": "text", "label": "Details", "required": False, "type": "text"})
        if full:
            form["view"] = {"text": "Browser-only artifact"}
        source.write_text(json.dumps(form))
        command = shlex.join([cli, "ask", "--timeout", str(timeout)])
        temporary = source.with_suffix(".tmp")
        status = source.with_suffix(".status")
        output(author, target, f"{command} < {source.name} > {temporary.name}; "
               f"printf '%s\n' $? > {status.name}; mv {temporary.name} {result.name}\n")

        def finish(expected):
            fixture.until(result.exists)
            fixture.until(status.exists)
            assert status.read_text().strip() == "0", f"sodactl exit {status.read_text()}"
            actual = json.loads(result.read_text())
            assert actual == expected, f"CLI result actual={actual!r} expected={expected!r}"

        return finish, result

    return submit


def redraw(terminal, after, label):
    start = terminal.until(CLEAR, after)
    return terminal.until(label, start)


def wait_for_pending(screen, title, number):
    deadline = time.monotonic() + 3
    for request_id in itertools.count(number):
        [*visible] = screen.request(request_id, "question_list")["result"]["questions"]
        if visible:
            [entry] = visible
            return entry
        assert time.monotonic() < deadline, f"missing pending question {title}"
        time.sleep(.025)


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-questions-") as directory, ExitStack() as stack:
        root = Path(directory)
        state = root / "sodashitsu-rust"
        project, receipts = [root / name for name in ("question-project", "receipts")]
        project.mkdir()
        receipts.mkdir()
        program = root / "inner"
        program.write_text(INNER.replace(
            "    os.write(fd, data)",
            f"    if data == {BACKGROUND!r}:\n"
            f"        os.write(1, {BACKGROUND_PAINT!r})\n"
            "        continue\n"
            "    os.write(fd, data)",
        ))
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": directory, "SODA_FIXTURE_RECEIPTS": str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        supervisor = with_socket(url, cookie)
        stack.callback(supervisor.socket.close)
        author, target = pane(stack, url, token, project)
        edit(url, cookie, {"op": "rename_pane", "pane_id": target["pane_id"], "label": "ASK_ORIGIN"})
        submit = questions(cli, author, target, project)
        destination = edit(url, cookie, {"op": "add_tab", "workspace_id": target["workspace_id"],
                                         "cwd": str(project), "shell": str(program)})
        displayed = destination["pane_id"]
        edit(url, cookie, {"op": "focus_pane", "pane_id": displayed})
        run = pane_run(url, cookie, displayed)
        viewer = root / "viewer.pid"
        record = receipts / displayed

        with outer(soda, [], viewer, root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, record, b"A")
            pid = int(viewer.read_text())
            sockets = inner_sockets(pid)
            finish, result = submit("DRAW_FENCE")
            try:
                end = redraw(terminal, start, b" 2. second")
            except AssertionError:
                print("question observation failed", repr(bytes(terminal.data[start:])[-2500:]),
                      result.read_text() if result.exists() else "CLI did not complete", flush=True)
                raise
            assert b"DRAW_FENCE" in terminal.data[start:end]
            assert b"Intro text" in terminal.data[start:end]
            assert b"Question hint" in terminal.data[start:end]
            assert b"From " in terminal.data[start:end] and b"ASK_ORIGIN" in terminal.data[start:end]
            assert inner_sockets(pid) == sockets
            assert supervisor.input(displayed, run, BACKGROUND)["accepted_bytes"] == len(BACKGROUND)
            # A committed pane update used to close the shared connection
            # after waiting three seconds for an ACK while the form was shown.
            time.sleep(3.35)
            assert not result.exists()
            with suspended_output(viewer) as slave:
                os.write(terminal.fd, b"2\r")
                wait_tty_input_drained(slave)
                os.write(terminal.fd, EARLY)
                wait_tty_input_drained(slave)
                assert not result.exists() and received(record) == b"A"
            end = redraw(terminal, end, b"2 selected")
            terminal.until(b">2. second", end)
            assert not result.exists() and received(record) == b"A"
            os.write(terminal.fd, b"\x1b[13u")
            finish(ANSWERED)
            end = redraw(terminal, end, UPDATED)
            send_when_ready(terminal, record, b"B")
            assert received(record) == b"AB"
            print("ok real answer across the existing management socket, with blocked paint and input/paste fenced", flush=True)

            resize(terminal.fd, 30, 6)
            finish, _ = submit("SCROLL_FORM", long=True)
            end = redraw(terminal, end, b"SCROLL_FORM")
            for _ in range(19):
                os.write(terminal.fd, b"\x1b[6~")
                end = redraw(terminal, end, b"Question")
                if b"CHOICE_END" in terminal.data[end:]:
                    break
            else:
                raise AssertionError("long option could not be read by scrolling")
            assert "長い".encode() in terminal.data
            os.write(terminal.fd, b"\x1b")
            finish(CANCELLED)
            end = redraw(terminal, end, marker(displayed))
            print("ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI", flush=True)

            resize(terminal.fd, 100, 30)
            for count, selected, answer in ((1, b'1', 'one'), (9, b'9', 'v9')):
                finish, _ = submit(f'SINGLE_{count}', count=count)
                end = redraw(terminal, end, f'SINGLE_{count}'.encode())
                end = terminal.until(f'{count}. '.encode(), end)
                os.write(terminal.fd, selected)
                end = redraw(terminal, end, f'{count} selected'.encode())
                os.write(terminal.fd, b'\r')
                finish({'status': 'answered', 'answers': {'pick': answer}})
                end = redraw(terminal, end, marker(displayed))

            finish, _ = submit("RICH_FORM", rich=True)
            end = redraw(terminal, end, b"RICH_FORM")
            end = terminal.until(b"PgUp/PgDn: scroll", end)
            os.write(terminal.fd, b" ")
            end = redraw(terminal, end, b"RICH_FORM")
            end = terminal.until(b"PgUp/PgDn: scroll", end)
            os.write(terminal.fd, b"\x13")
            finish({"status": "answered", "answers": {"pick": "one"}})
            end = redraw(terminal, end, marker(displayed))

            finish, _ = submit("FULL_ONLY", full=True)
            finish({"status": "unavailable", "reason": "no_screen"})
            assert b"FULL_ONLY" not in terminal.data

            browser = with_socket(url, cookie)
            stack.callback(browser.socket.close)
            assert browser.request(20, "question_subscribe")["result"]["questions"] == []
            finish, _ = submit("OTHER_SCREEN")
            end = redraw(terminal, end, b"OTHER_SCREEN")
            row = wait_for_pending(browser, "OTHER_SCREEN", 21)
            assert row["origin"]["run_id"] == target["run_id"]
            assert browser.request(42, "question_respond", {"id": row["id"], "run_id": target["run_id"],
                                  "action": "answer", "answers": ANSWERED["answers"]})["result"]["accepted"]
            finish(ANSWERED)
            end = redraw(terminal, end, marker(displayed))
            assert browser.request(43, "question_list")["result"]["questions"] == []
            browser.close()

            finish, _ = submit("QUESTION_TIMEOUT", timeout=700)
            end = redraw(terminal, end, b"QUESTION_TIMEOUT")
            finish({"status": "timeout"})
            end = redraw(terminal, end, marker(displayed))
            send_when_ready(terminal, record, b"C")
            assert received(record) == b"ABC"
            print("ok another screen's answer and a real deadline restored the same interactive tab", flush=True)

            finish, _ = submit("QUESTION_QUIT", timeout=1200)
            end = redraw(terminal, end, b"QUESTION_QUIT")
            os.write(terminal.fd, QUIT)
            restored(terminal, start, attrs, 0, owned=True)
            finish({"status": "timeout"})
            assert pane_run(url, cookie, displayed) == run
            print("ok Ctrl+B q restored the outer terminal while the last question expired without a duplicate answer", flush=True)

        explicit = ["tui", "--input", "--state-dir", str(state), "--tab", destination["tab_id"]]
        with outer(soda, explicit, root / "fixed.pid", root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(displayed))
            finish, _ = submit("FIXED_TAB_QUESTION")
            finish({"status": "unavailable", "reason": "no_screen"})
            assert b"FIXED_TAB_QUESTION" not in terminal.data
            send_when_ready(terminal, record, b"D")
            leave(terminal, start, attrs)

        with outer(soda, [], root / "new.pid", root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, record, b"E")
            _, result = submit("QUESTION_OWNER_STOPS")
            end = redraw(terminal, start, b"QUESTION_OWNER_STOPS")
            stop(url, cookie, supervisor, (target["pane_id"], target["run_id"]))
            redraw(terminal, end, marker(displayed))
            send_when_ready(terminal, record, b"F")
            if result.exists():
                assert json.loads(result.read_text()) == {"status": "cancelled", "reason": "pane_ended"}
            assert received(record) == b"ABCDEF"
            leave(terminal, start, attrs)
        print("ok fixed tabs do not register, a fresh default attachment does, and origin run stop closes the form", flush=True)


if __name__ == "__main__":
    binaries = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if len(sys.argv) == 4 and sys.argv[3] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(*binaries)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), *binaries, "--isolated"], check=True)
