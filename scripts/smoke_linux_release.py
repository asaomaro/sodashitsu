"""Exercise two extracted GNU Linux core releases in an isolated environment."""
import argparse
from hashlib import sha256
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
from urllib.parse import urlsplit

from native_ws import WebSocket
import smoke_machine_ssh as fixture
from smoke_terminal_default_launch import concurrent, pane_run
from smoke_terminal_input import INNER, MARKER, create_pane
from smoke_terminal_viewer import wait_for_panel


def tracked(repo, commit, path):
    return subprocess.check_output(["git", "-C", repo, "show", f"{commit}:{path}"], timeout=10)


def extract(archive, directory, commit, repo):
    names = {"bin/soda", "bin/sodactl", "INSTALL.md", "manifest.json"}
    source_files = subprocess.check_output(
        ["git", "-C", repo, "ls-tree", "-r", "--name-only", commit,
         "libexec/sodashitsu/cursor-summary/"], timeout=10, text=True,
    ).splitlines()
    adapter = {"libexec/sodashitsu/cursor-summary/" + name for name in
               ("worker.mjs", "runtime.mjs", "package.json", "package-lock.json")}
    # An older baseline archive need not contain the optional adapter. Validate
    # the exact resources declared by each tested source revision.
    if source_files:
        assert adapter.issubset(source_files)
        names.update(adapter)
    with tarfile.open(archive, "r:gz") as package:
        members = package.getmembers()
        package_root, separator, _ = members[0].name.partition("/")
        assert separator and re.fullmatch(r"sodashitsu-linux-x86_64-[0-9a-f]{12}", package_root)
        assert len(members) == len(names)
        assert {member.name for member in members} == {package_root + "/" + name for name in names}
        for member in members:
            assert member.isfile() and 0 < member.size <= 128 * 1024 * 1024
        package.extractall(directory, filter="data")
    release = directory / package_root
    manifest = json.loads((release / "manifest.json").read_bytes())
    assert manifest["target"] == "x86_64-unknown-linux-gnu" and manifest["profile"] == "release"
    assert manifest["sourceCommit"] == commit
    assert re.fullmatch(r"[0-9a-f]{40}", manifest["instructionsCommit"])
    assert package_root.endswith(manifest["sourceCommit"][:12])
    assert set(manifest["files"]) == names - {"manifest.json"}
    for name, record in manifest["files"].items():
        path = release / name
        with path.open("rb") as contents:
            assert record == {"bytes": path.stat().st_size,
                              "sha256": sha256(contents.read()).hexdigest()}
    assert (release / "INSTALL.md").read_bytes() == tracked(
        repo, manifest["instructionsCommit"], "docs/linux-release.md",
    )
    for name in names & adapter:
        assert (release / name).read_bytes() == tracked(repo, commit, name)
    assert all(os.access(release / "bin" / name, os.X_OK) for name in ("soda", "sodactl"))
    return release / "bin", manifest


def isolated_environment(binaries, root):
    home = root / "home"
    home.mkdir(exist_ok=True)
    return {"PATH": str(binaries), "LANG": "C.UTF-8", "TERM": "xterm-256color",
            "HOME": str(home), "XDG_STATE_HOME": str(root / "xdg")}


def cli(binaries, environment, url, operation, secret, value):
    result = subprocess.run([binaries / "sodactl", operation, "--url", url],
                            env=dict(environment, **{secret: value}), stdin=subprocess.DEVNULL,
                            capture_output=True, text=True, timeout=12)
    assert result.returncode == 0 and not result.stderr, f"packaged CLI {operation} failed"
    return result.stdout.strip()


def state_from_cli(binaries, environment, url, session):
    assert json.loads(cli(binaries, environment, url, "session", "SODA_SESSION", session)) == {
        "authenticated": True,
    }
    return json.loads(cli(binaries, environment, url, "state", "SODA_SESSION", session))["snapshot"]


def asset(url, path, expected):
    endpoint = urlsplit(url)
    connection = HTTPConnection(endpoint.hostname, endpoint.port, timeout=5)
    try:
        connection.request("GET", path)
        response = connection.getresponse()
        assert response.status == 200
        payload = response.read(16 * 1024 * 1024 + 1)
        assert payload == expected, f"the served {path} differed from the fixed release source"
    finally:
        connection.close()


def verify_view(url, cookie, pane, run, project, message):
    connection = WebSocket(url, cookie.split("=", 1)[1])
    try:
        connection.subscribe(pane, run)
        wait_for_panel(connection, MARKER)
        before = (project / "received").read_bytes()
        connection.input(pane, run, message)
        fixture.until(lambda: (project / "received").read_bytes() == before + message)
    finally:
        connection.socket.close()


def pane_process(project):
    pid = int((project / "shell.pid").read_text())
    started = fixture.process_start(pid)
    assert started is not None
    return pid, started


def stopped(server, identity):
    assert server.returncode == 0
    pid, started = identity
    fixture.until(lambda: fixture.process_start(pid) != started)


def restart(binaries, environment, root, state, session, pane, expected_workspaces, message, assets):
    fixture.binary = str(binaries / "soda")
    project = root / "project"
    with fixture.server(state, environment, root) as (server, url, token):
        assert token is None
        for path, expected in assets.items():
            asset(url, path, expected)
        actual = state_from_cli(binaries, environment, url, session)
        assert actual["workspaces"] == expected_workspaces
        cookie = f"soda_rust_session={session}"
        endpoint = f"/api/v1/panes/{pane}"
        status, _, current = fixture.http(url, "GET", endpoint + "/status", cookie=cookie)
        assert status == 200 and current["status"] == "not_running"
        status, _, started = fixture.http(url, "POST", endpoint + "/start", cookie=cookie)
        assert status == 200 and started == {"started": True}
        run = pane_run(url, cookie, pane)
        verify_view(url, cookie, pane, run, project, message)
        identity = pane_process(project)
    stopped(server, identity)
    return run


def refuse_occupied_port(binaries, environment, root, state):
    records = [state / filename for filename in ("session.json", "auth.json")]
    before = {path: path.read_bytes() for path in records}
    with socket.socket() as other:
        other.bind(("127.0.0.1", 0))
        other.listen()
        address = f"127.0.0.1:{other.getsockname()[1]}"
        operation = subprocess.run(
            [binaries / "soda", "serve", "--state-dir", state, "--listen", address],
            env=environment, cwd=root, capture_output=True, stdin=subprocess.DEVNULL, timeout=12,
        )
        assert operation.returncode == 1 and not operation.stdout
        assert b"cannot bind the listener" in operation.stderr and b"token_created" not in operation.stderr
    assert all(path.read_bytes() == before[path] for path in records)


def web_assets(repo, commit):
    return {url: tracked(repo, commit, name) for url, name in (
        ("/", "web/dist/index.html"), ("/assets/app.js", "web/dist/assets/app.js"),
    )}


def run(older, newer, original_commit, replacement_commit, repo):
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True, timeout=5)
    with tempfile.TemporaryDirectory(prefix="soda-install-") as temporary:
        root = Path(temporary)
        assert original_commit != replacement_commit
        original, original_manifest = extract(older, root, original_commit, repo)
        replacement, replacement_manifest = extract(newer, root, replacement_commit, repo)
        assert original_manifest["files"]["bin/soda"] != replacement_manifest["files"]["bin/soda"]
        assert not shutil.which("node", path=str(original)) and not shutil.which("node", path=str(replacement))
        base_env = isolated_environment(original, root)
        update_env = isolated_environment(replacement, root)
        initial_assets = web_assets(repo, original_commit)
        updated_assets = web_assets(repo, replacement_commit)
        program = root / "inner"
        program.write_text(INNER.replace("tty.setraw(0)",
            'Path("shell.pid").write_text(str(os.getpid()))\ntty.setraw(0)', 1))
        program.chmod(0o700)
        state = root / "state"
        project = root / "project"
        project.mkdir()

        fixture.binary = str(original / "soda")
        with fixture.server(state, base_env, root) as (server, url, token):
            assert token
            session = cli(original, base_env, url, "login", "SODA_TOKEN", token)
            assert re.fullmatch(r"[A-Za-z0-9_-]{43}", session)
            assert not state_from_cli(original, base_env, url, session)["workspaces"]
            for path, expected in initial_assets.items():
                asset(url, path, expected)
            cookie = f"soda_rust_session={session}"
            pane, initial = create_pane(url, cookie, project, program)
            verify_view(url, cookie, pane, initial, project, b"FIRST")
            workspaces = state_from_cli(original, base_env, url, session)["workspaces"]
            assert len(workspaces) == 1
            identity = pane_process(project)
        stopped(server, identity)
        print("ok fresh extracted release served the pinned Vue, authenticated the CLI and exchanged real PTY bytes", flush=True)

        same = restart(original, base_env, root, state, session, pane, workspaces, b"RESTARTED", initial_assets)
        assert same != initial
        print("ok ordinary restart kept the authenticated layout and created a different run", flush=True)

        refuse_occupied_port(replacement, update_env, root, state)
        recovered = restart(original, base_env, root, state, session, pane, workspaces, b"RECOVERED", initial_assets)
        assert recovered not in (initial, same)
        print("ok a failed packaged upgrade left saved files untouched and the original package restored them", flush=True)

        updated = restart(replacement, update_env, root, state, session, pane, workspaces, b"UPDATED", updated_assets)
        assert updated not in (initial, same, recovered)
        print("ok updating to another fixed archive preserved the workspace and used the replacement Rust binary", flush=True)

        cold_state = Path(update_env["XDG_STATE_HOME"]) / "sodashitsu-rust"
        assert not cold_state.exists()
        concurrent(str(replacement / "soda"), root, cold_state, dict(update_env, SHELL=str(program)))
        print("ok default launch of the extracted replacement started from a new state in two real TTYs", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path)
    parser.add_argument("replacement", type=Path)
    parser.add_argument("--original-commit", required=True)
    parser.add_argument("--replacement-commit", required=True)
    parser.add_argument("--outside", nargs=3, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if not __debug__:
        parser.error("release verification requires Python assertions")
    if not all(re.fullmatch(r"[0-9a-f]{40}", value)
               for value in (args.original_commit, args.replacement_commit)):
        parser.error("both source commits must be full lowercase commit IDs")
    namespaces = [os.readlink(f"/proc/self/ns/{item}") for item in ("mnt", "net", "pid")]
    if args.outside is None:
        subprocess.run([
            "unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
            "--pid", "--fork", "--kill-child", "--mount-proc", "--net",
            sys.executable, str(Path(__file__).resolve()), str(args.original.resolve(strict=True)),
            str(args.replacement.resolve(strict=True)), "--original-commit", args.original_commit,
            "--replacement-commit", args.replacement_commit, "--outside", *namespaces,
        ], check=True)
    else:
        if os.getpid() != 1 or any(left == right for left, right in zip(namespaces, args.outside, strict=True)):
            parser.error("the test worker requires private mount, PID and network namespaces")
        run(args.original, args.replacement, args.original_commit, args.replacement_commit,
            Path(__file__).resolve().parents[1])


if __name__ == "__main__":
    main()
