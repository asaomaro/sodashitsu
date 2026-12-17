"""Verify Wayland WebView Japanese IME (Sway + IBus/Mozc + DOM composition + PNG paste) and non-Sway Wayland compositor (labwc 0.7.1 + input + PNG paste)."""
import base64
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from urllib.parse import parse_qs, urlsplit

import desktop_accessibility as gui
from native_ws import WebSocket
from smoke_agent_conversation import login
from smoke_desktop_webview import (
    ENTRY,
    TERMINAL,
    TOKEN,
    WINDOW,
    close,
    observe_vue,
    trace_browser,
    visible_terminal_line,
)
from smoke_desktop_webview_clipboard import PASTE, files, received
from smoke_desktop_webview_ime import OBSERVE
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import IMAGES, terminate
from smoke_terminal_input import INNER, create_pane, payload, requests
from smoke_terminal_viewer import query_session
from smoke_terminal_wayland_input import headless_sway, run_wtype, wayland_env

JAPANESE = "日本"


def ensure_isolated_dbus():
    if os.environ.get("SODA_WL_WEBVIEW_ISOLATED") == "1":
        return
    env = dict(os.environ, SODA_WL_WEBVIEW_ISOLATED="1")
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "GTK_IM_MODULE", "XMODIFIERS"):
        env.pop(key, None)
    res = subprocess.run(["dbus-run-session", "--", sys.executable, *sys.argv], env=env)
    raise SystemExit(res.returncode)


def clean_wayland_env(env: dict[str, str]) -> dict[str, str]:
    out = dict(env)
    for k in list(out):
        if k.startswith(("SODA_", "SODASHITSU_", "WSL_", "SSH_")) or k in ("DISPLAY", "XAUTHORITY", "WAYLAND_SOCKET"):
            out.pop(k, None)
    return out


def ime_events(arrivals) -> list[tuple[str, str]]:
    found = []
    for raw in list(arrivals):
        if not raw.startswith(b"/ime-event?"):
            continue
        query = parse_qs(urlsplit(raw.decode()).query, keep_blank_values=True)
        found.append((query["name"][0], query["text"][0]))
    return found


@contextmanager
def ibus_wayland_daemon(root: Path, wl_env: dict[str, str]):
    home = root / "ibus-home"
    mozc_cfg = home / ".config/mozc"
    mozc_cfg.mkdir(parents=True, mode=0o700, exist_ok=True)
    (mozc_cfg / "ibus_config.textproto").write_text(
        'engines {\n  name : "mozc-jp"\n  longname : "Mozc"\n  layout : "default"\n}\nactive_on_launch: true\n',
        encoding="utf-8",
    )
    log_path = root / "ibus.log"
    env = clean_wayland_env(wl_env)
    env.update(
        DBUS_SESSION_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
        HOME=str(home),
        XDG_CONFIG_HOME=str(home / ".config"),
        XDG_CACHE_HOME=str(home / ".cache"),
        XDG_DATA_HOME=str(home / ".local/share"),
        GTK_IM_MODULE="ibus",
    )
    with log_path.open("wb") as log_file:
        proc = subprocess.Popen(
            ["ibus-daemon", "--replace", "--cache=none", "--panel=disable", "--verbose"],
            env=env,
            stdout=log_file,
            stderr=log_file,
            stdin=subprocess.DEVNULL,
        )
    try:
        def ready():
            assert proc.poll() is None, log_path.read_text(errors="replace")[-2000:]
            res = subprocess.run(["ibus", "list-engine"], env=env, capture_output=True, text=True, timeout=5)
            return res.returncode == 0 and "mozc-jp" in res.stdout

        fixture.until(ready)
        yield env
    finally:
        subprocess.run(["ibus", "exit"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
        terminate(proc)


@contextmanager
def headless_labwc(root: Path):
    runtime_dir = root / "xdg-runtime"
    runtime_dir.mkdir(mode=0o700, exist_ok=True)
    cfg_dir = root / "labwc-cfg"
    cfg_dir.mkdir(mode=0o700, exist_ok=True)
    (cfg_dir / "rc.xml").write_text("<labwc_config></labwc_config>\n", encoding="utf-8")
    env = clean_wayland_env(wayland_env(runtime_dir))
    env["WLR_HEADLESS_OUTPUTS"] = "1"
    labwc_bin = shutil.which("labwc", path=env["PATH"])
    assert labwc_bin, f"labwc not found in {env['PATH']}"
    x11_unix = root / "x11-unix"
    x11_unix.mkdir(mode=0o1777, exist_ok=True)
    os.chmod(x11_unix, 0o1777)
    log_path = root / "labwc.log"
    with log_path.open("wb") as log_file:
        proc = subprocess.Popen(
            [
                "unshare",
                "--user",
                "--map-current-user",
                "--keep-caps",
                "--mount",
                "--propagation",
                "private",
                "sh",
                "-c",
                'mount --bind "$1" /tmp/.X11-unix && exec "$2" -C "$3"',
                "labwc-ns",
                str(x11_unix),
                labwc_bin,
                str(cfg_dir),
            ],
            env=env,
            stdout=log_file,
            stderr=log_file,
            stdin=subprocess.DEVNULL,
        )
    try:
        wl_display = None

        def ready():
            nonlocal wl_display
            assert proc.poll() is None, log_path.read_text(errors="replace")[-3000:]
            socks = sorted(s for s in runtime_dir.glob("wayland-*") if not s.name.endswith(".lock"))
            if not socks:
                return False
            wl_display = socks[0].name
            return True

        fixture.until(ready)
        env["WAYLAND_DISPLAY"] = wl_display
        # Verify single-seat via wayland-info
        wl_info = shutil.which("wayland-info", path=env["PATH"])
        assert wl_info, "wayland-info not found"
        info_res = subprocess.run([wl_info], env=env, capture_output=True, text=True, check=True, timeout=5)
        assert "'wl_seat'" in info_res.stdout and "seat0" in info_res.stdout, info_res.stdout[:500]
        yield env
    finally:
        terminate(proc)


def login_and_focus_terminal(screen, child, wl_env: dict[str, str], token: str):
    form = screen.observe(child.pid, WINDOW, "token", "ログイン", PASTE)
    assert form[PASTE].get_state_set().contains(screen.atspi.StateType.SENSITIVE), "Wayland image action disabled"
    entry = form["token"]
    assert entry.get_component_iface().grab_focus()
    fixture.until(lambda: entry.get_state_set().contains(screen.atspi.StateType.FOCUSED))
    run_wtype(wl_env, "-s", "200", "-d", "15", "--", token)
    btn = form["ログイン"]
    assert btn.get_n_actions() > 0 and btn.do_action(0)
    # Dismiss first-run welcome modal if shown
    def after_login():
        tree = screen.tree(child.pid)
        if "スキップ" in tree:
            skip = tree["スキップ"]
            if skip.get_n_actions() > 0:
                skip.do_action(0)
            return False
        if "ログイン" not in tree and "soda へようこそ" not in tree and not any(k.startswith("token") for k in tree) and len(tree) > 3:
            return True
        return False

    fixture.until(after_login)
    tree = screen.tree(child.pid)
    # Focus xterm textarea (prefer exact Terminal input / ENTRY)
    term_entry = tree.get("Terminal input") or tree.get(ENTRY) or next(
        (v for k, v in tree.items() if v.get_role_name() in ("entry", "text") and k not in ("", "token")),
        None,
    )
    assert term_entry is not None, f"no terminal input in AT-SPI tree: {[(k, v.get_role_name()) for k, v in tree.items()]}"
    assert term_entry.get_component_iface().grab_focus()
    fixture.until(lambda: term_entry.get_state_set().contains(screen.atspi.StateType.FOCUSED))


def put_wayland_png(wl_env: dict[str, str], image: bytes):
    wl_copy = shutil.which("wl-copy", path=wl_env["PATH"])
    wl_paste = shutil.which("wl-paste", path=wl_env["PATH"])
    assert wl_copy and wl_paste, (wl_copy, wl_paste)
    subprocess.run(
        [wl_copy, "--type", "image/png"],
        input=image,
        env=wl_env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=True,
        timeout=5,
    )
    fixture.until(
        lambda: "image/png"
        in subprocess.run(
            [wl_paste, "--list-types"],
            env=wl_env,
            capture_output=True,
            text=True,
            timeout=5,
        ).stdout
    )


def click_paste_image(screen, child):
    btn = screen.observe(child.pid, PASTE)[PASTE]
    assert btn.get_n_actions() > 0 and btn.do_action(0)


@contextmanager
def launch_webview(desktop: Path, url: str, env: dict[str, str], log_path: Path):
    with log_path.open("wb") as log_file:
        child = subprocess.Popen(
            [str(desktop), "--url", url],
            env=env,
            stdout=log_file,
            stderr=log_file,
            stdin=subprocess.DEVNULL,
        )
    try:
        yield child
    finally:
        if child.poll() is None:
            terminate(child)


def run_part1_sway_ibus_ime(soda: Path, desktop: Path, screen):
    fixture.binary = str(soda)
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-wl-wv-ime-") as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / "project"
        project.mkdir(mode=0o700)
        wl_env = clean_wayland_env(stack.enter_context(headless_sway(root)))
        ibus_env = stack.enter_context(ibus_wayland_daemon(root, wl_env))

        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "state"
        srv_env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(state, srv_env, project))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)

        observe, arrivals = observe_vue(url, OBSERVE, (b"/ime-ready", b"/ime-event?"))
        tap = stack.enter_context(trace_browser(url, local_http=observe, capture_requests=True))

        wv_env = dict(wl_env)
        wv_env.update(
            DBUS_SESSION_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
            GDK_BACKEND="wayland",
            GTK_IM_MODULE="ibus",
            GTK_A11Y="atspi",
            NO_AT_BRIDGE="0",
            HOME=ibus_env["HOME"],
            XDG_CONFIG_HOME=ibus_env["XDG_CONFIG_HOME"],
            XDG_CACHE_HOME=ibus_env["XDG_CACHE_HOME"],
            XDG_DATA_HOME=ibus_env["XDG_DATA_HOME"],
            TMPDIR=str(root),
            LANG="C.UTF-8",
        )
        with launch_webview(desktop, tap.url, wv_env, root / "webview.log") as child:
            login_and_focus_terminal(screen, child, wl_env, token)
            fixture.until(lambda: b"/ime-ready" in arrivals)
            fixture.until(lambda: any(c.get("method") == "pane_ack" for c in tap.commands))
            offset = len(tap.commands)

            subprocess.run(["ibus", "engine", "xkb:us::eng"], env=ibus_env, timeout=5)
            fixture.until(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "xkb:us::eng")
            run_wtype(wl_env, "-s", "200", "a")
            fixture.until(lambda: received(project) == b"a")

            subprocess.run(["ibus", "engine", "mozc-jp"], env=ibus_env, timeout=5)
            fixture.until(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "mozc-jp")
            time.sleep(0.3)

            # Keep a single virtual keyboard alive from preedit through Return commit;
            # exiting wtype mid-preedit destroys its virtual keyboard and resets GTK/IBus preedit.
            wtype = shutil.which("wtype", path=wl_env["PATH"])
            assert wtype, "wtype not found"
            ime_proc = subprocess.Popen(
                [wtype, "-s", "200", "-d", "30", "nihon ", "-s", "2000", "-k", "Return", "-s", "300"],
                env=wl_env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                fixture.until(lambda: ("compositionupdate", JAPANESE) in ime_events(arrivals))
                assert any(name == "compositionstart" for name, _ in ime_events(arrivals))
                assert not any(name == "compositionend" for name, _ in ime_events(arrivals)), ime_events(arrivals)
                assert received(project) == b"a", f"preedit leaked to PTY: {received(project)!r}"
                assert [payload(item) for item in requests(tap, offset)] == [b"a"]
                _, stderr = ime_proc.communicate(timeout=10)
                assert ime_proc.returncode == 0, stderr
            finally:
                if ime_proc.poll() is None:
                    terminate(ime_proc)

            fixture.until(lambda: ("compositionend", JAPANESE) in ime_events(arrivals))
            expected = f"a{JAPANESE}".encode()
            try:
                fixture.until(lambda: received(project) == expected)
            except AssertionError as err:
                raise AssertionError((received(project), expected, ime_events(arrivals))) from err

            # Switch back to ASCII, paste PNG from real Wayland clipboard, then type 'z'
            subprocess.run(["ibus", "engine", "xkb:us::eng"], env=ibus_env, timeout=5)
            fixture.until(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "xkb:us::eng")
            image = base64.b64decode(IMAGES["png"])
            put_wayland_png(wl_env, image)
            click_paste_image(screen, child)
            try:
                fixture.until(lambda: len(files(state)) == 1)
            except AssertionError as err:
                log_text = (root / "webview.log").read_text(errors="replace")[-1000:]
                raise AssertionError(f"Wayland PNG paste failed; webview.log={log_text!r}") from err
            saved_path, = files(state)
            assert saved_path.read_bytes() == image
            expected += os.fsencode(saved_path)
            fixture.until(lambda: received(project) == expected)

            run_wtype(wl_env, "-s", "200", "z")
            expected += b"z"
            fixture.until(lambda: received(project) == expected)
            observed = requests(tap, offset)
            assert b"".join(payload(item) for item in observed) == expected
            assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target for item in observed)
            assert [text for name, text in ime_events(arrivals) if name == "compositionend"] == [JAPANESE]
            close(screen, child)

        # Verify same pane stays live after WebView exit
        ws = WebSocket(url, query_session(operator))
        stack.callback(ws.socket.close)
        ws.subscribe(*target)
        ws.input(*target, b"POST1")
        fixture.until(lambda: received(project) == expected + b"POST1")
        print("ok Part 1 (Wayland Sway + IBus/Mozc WebView): preedit isolated, 日本 committed once, Wayland PNG pasted, pane live after exit", flush=True)


def run_part2_labwc_wayland(soda: Path, desktop: Path, screen):
    fixture.binary = str(soda)
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-wl-wv-labwc-") as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / "project"
        project.mkdir(mode=0o700)
        wl_env = stack.enter_context(headless_labwc(root))

        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "state"
        srv_env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(state, srv_env, project))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)

        wv_env = dict(wl_env)
        wv_env.update(
            DBUS_SESSION_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
            GDK_BACKEND="wayland",
            GTK_A11Y="atspi",
            NO_AT_BRIDGE="0",
            HOME=str(root),
            TMPDIR=str(root),
            LANG="C.UTF-8",
        )
        with launch_webview(desktop, url, wv_env, root / "webview.log") as child:
            login_and_focus_terminal(screen, child, wl_env, token)
            time.sleep(0.5)

            run_wtype(wl_env, "-s", "200", "k")
            fixture.until(lambda: received(project) == b"k")

            image = base64.b64decode(IMAGES["png"])
            put_wayland_png(wl_env, image)
            click_paste_image(screen, child)
            try:
                fixture.until(lambda: len(files(state)) == 1)
            except AssertionError as err:
                log_text = (root / "webview.log").read_text(errors="replace")[-1000:]
                raise AssertionError(f"Wayland PNG paste failed; webview.log={log_text!r}") from err
            saved_path, = files(state)
            assert saved_path.read_bytes() == image
            expected = b"k" + os.fsencode(saved_path)
            fixture.until(lambda: received(project) == expected)
            close(screen, child)

        ws = WebSocket(url, query_session(operator))
        stack.callback(ws.socket.close)
        ws.subscribe(*target)
        ws.input(*target, b"POST2")
        fixture.until(lambda: received(project) == expected + b"POST2")
        print("ok Part 2 (non-Sway Wayland labwc 0.7.1 WebView): single-seat verified, key & Wayland PNG pasted, pane live after exit", flush=True)


if __name__ == "__main__":
    ensure_isolated_dbus()
    if len(sys.argv) != 3:
        raise SystemExit(f"usage: {sys.argv[0]} <path-to-soda> <path-to-soda-desktop-webview>")
    soda_bin = Path(sys.argv[1]).resolve()
    desktop_bin = Path(sys.argv[2]).resolve()
    screen = gui.Screen()
    run_part1_sway_ibus_ime(soda_bin, desktop_bin, screen)
    run_part2_labwc_wayland(soda_bin, desktop_bin, screen)
