"""Observe the numbered workspace chooser through real PTYs and native state."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import termios
import uuid

from native_ws import WebSocket
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_tab import INNER
from smoke_terminal_tab_navigation import blocked_output, document, received, started, wait_tty_input_drained
from smoke_terminal_viewer import RESTORE, fixture, login, query_session, resize, screen

PICK = b"\x02u"
MENU = b"Choose workspace"


def uid():
    return str(uuid.uuid4())


def create_document(state, root, program):
    state.mkdir(mode=0o700)
    group = {"id":uid(), "label":"Collapsed group", "collapsed":True}
    projects = {}
    for label in ("bravo", "charlie", "hidden", "origin", "delta"):
        directory = root / label
        directory.mkdir()
        pane = {"id":uid(), "label":None, "content":{"kind":"terminal", "cwd":str(directory), "shell":str(program)}}
        tab = {"id":uid(), "label":"", "focused_pane_id":pane["id"], "zoomed_pane_id":None,
               "layout":{"kind":"pane","pane_id":pane["id"]}, "views":[], "panes":[pane]}
        title = "日本の作業" if label == "charlie" else label.upper()
        workspace = {"id":uid(), "label":title, "cwd":str(directory), "project_dir":None,
                     "group_id":group["id"] if label in ("origin","hidden") else None,
                     "active_tab_id":tab["id"], "tabs":[tab]}
        projects[label] = workspace["id"], tab["id"], pane["id"], directory, workspace
    origin = projects["origin"]
    body = {"schema_version":1, "snapshot":{
        "saved_ms":0, "groups":[group], "workspaces":[project[-1] for project in projects.values()],
        "focus":{"workspace_id":origin[0],"tab_id":origin[1],"pane_id":origin[2]},
    }}
    record = state / "session.json"
    record.write_text(json.dumps(body))
    record.chmod(0o600)
    return projects


def focus(url, cookie):
    return document(url, cookie)["focus"]["workspace_id"]


def open_picker(terminal, labels):
    offset = len(terminal.data)
    # The first physical frame may precede the viewer's input-ready ACK.
    for attempt in range(10):
        os.write(terminal.fd, PICK)
        try:
            end = terminal.until(MENU, offset, timeout=0.35)
            break
        except AssertionError:
            if attempt == 9:
                raise
    for index, name in enumerate(labels, 1):
        end = terminal.until(f"{index}. {name}".encode(), end)
    rows = screen(terminal.data[:end])["lines"]
    for index, name in enumerate(labels, 1):
        assert rows[index].startswith(f"{index}. {name}")
    assert not any("HIDDEN" in row for row in rows)
    if "ORIGIN" not in labels:
        assert not any("ORIGIN" in row for row in rows)
    return end


def picked(terminal, after, url, cookie, project, printed):
    terminal.until(printed, after)
    fixture.until(lambda: focus(url, cookie) == project[0])


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-workspaces-") as directory:
        root = Path(directory)
        env = {"PATH":"/usr/bin:/bin","HOME":directory,"LANG":"C.UTF-8","TERM":"xterm-256color"}
        state = root / "state"
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        projects = create_document(state, root, program)
        with fixture.server(state, env, root) as (server, url, token):
            cookie = login(url, token)
            runs = {}
            for label in ("origin", "bravo", "charlie"):
                project = projects[label]
                assert fixture.http(url, "POST", f"/api/v1/panes/{project[2]}/start", cookie=cookie)[0] == 200
                runs[label] = pane_run(url, cookie, project[2])
                fixture.until((project[3] / "received").is_file)
            args = ["--state-dir", str(state)]
            origin, bravo, charlie, delta = (projects[key] for key in ("origin", "bravo", "charlie", "delta"))
            viewer = root / "chooser.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"ORIGIN")
                end = open_picker(terminal, ["ORIGIN", "BRAVO", "日本の作業", "DELTA"])
                os.write(terminal.fd, b"IGNORED" + b"\x1b[200~4\x1b[201~")
                assert fixture.http(url, "DELETE", f"/api/v1/workspaces/{bravo[0]}", cookie=cookie)[0] == 200
                assert focus(url, cookie) == origin[0]
                with blocked_output(viewer, terminal, b"3") as slave:
                    os.write(terminal.fd, b"BEFORE_DRAW\x1b[200~STAGED\x1b[201~")
                    wait_tty_input_drained(slave)
                    assert focus(url, cookie) == origin[0]
                    assert received(origin[3]) == received(charlie[3]) == b""
                picked(terminal, end, url, cookie, charlie, b"CHARLIE")
                assert received(origin[3]) == received(charlie[3]) == b""
                assert pane_run(url, cookie, charlie[2]) == runs["charlie"]
                print("ok the shown number retained the same workspace after a preceding row disappeared", flush=True)

                for cancel in (b"\x1b", b"9", None, "resize"):
                    end = open_picker(terminal, ["日本の作業", "DELTA"])
                    if cancel == "resize":
                        resize(terminal.fd, 51, 12)
                    elif cancel is not None:
                        os.write(terminal.fd, cancel)
                    terminal.until(b"CHARLIE", end)
                    assert focus(url, cookie) == charlie[0]
                    assert received(charlie[3]) == b""
                print("ok Escape, missing number, timeout and resize returned to the original workspace", flush=True)

                end = open_picker(terminal, ["日本の作業", "DELTA"])
                os.write(terminal.fd, b"2")
                picked(terminal, end, url, cookie, delta, b"no running pane")
                # The status must be visible in the current narrow frame, not
                # merely present somewhere in the output history.
                assert "no running pane" in screen(terminal.data)["lines"][0]
                end = open_picker(terminal, ["日本の作業", "DELTA"])
                os.write(terminal.fd, b"1")
                picked(terminal, end, url, cookie, charlie, b"CHARLIE")
                assert pane_run(url, cookie, origin[2]) == runs["origin"]
                print("ok a stopped destination saved focus and could open the chooser again", flush=True)

                end = open_picker(terminal, ["日本の作業", "DELTA"])
                assert fixture.http(url, "DELETE", f"/api/v1/workspaces/{delta[0]}", cookie=cookie)[0] == 200
                os.write(terminal.fd, b"2")
                terminal.until(b"CHARLIE", end)
                assert focus(url, cookie) == charlie[0]
                assert received(charlie[3]) == b""
                leave(terminal, start, attrs)
            print("ok removal of the displayed destination kept focus and restored the outer TTY", flush=True)
            with outer(soda, args, root / "again.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"CHARLIE")
                assert pane_run(url, cookie, charlie[2]) == runs["charlie"]
                leave(terminal, start, attrs)
            print("ok a new default terminal followed the saved workspace and the same run", flush=True)
            with outer(soda, args, root / "closing.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"CHARLIE")
                end = open_picker(terminal, ["日本の作業"])
                observer = WebSocket(url, query_session(cookie))
                try:
                    observer.subscribe(charlie[2], runs["charlie"])
                    observer.input(charlie[2], runs["charlie"], b"u")
                    while "UPDie" not in observer.text():
                        observer.event()
                    os.write(terminal.fd, b"\x1b")
                    terminal.until(b"UPDie", end)
                    assert received(charlie[3]) == b"u"
                    print("ok cancelling the chooser painted the pending update in the original run", flush=True)

                    end = open_picker(terminal, ["日本の作業"])
                    observer.input(charlie[2], runs["charlie"], b"z")
                    while "POSTie" not in observer.text():
                        observer.event()
                    server.terminate()
                finally:
                    observer.socket.close()
                try:
                    restored = terminal.until(RESTORE, end, forbidden=b"POSTie", timeout=1.5)
                except AssertionError as error:
                    raise AssertionError(f"shutdown after a terminal update, suffix {bytes(terminal.data[end:])!r}") from error
                terminal.until(b"VIEWER_STATUS_", restored)
                assert restored > start and termios.tcgetattr(terminal.fd) == attrs
                assert received(charlie[3]) == b"uz" and server.wait(timeout=12) == 0
            print("ok shutdown after a terminal update in the chooser promptly restored the outer TTY", flush=True)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated"], check=True)
