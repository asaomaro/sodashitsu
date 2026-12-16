"""Drive real Wayland input (Sway headless + foot + wtype + Kitty CSI > 3 u) into `soda tui` and an isolated pane."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import terminate
from smoke_terminal_input import INNER, create_pane, payload, requests
from smoke_terminal_viewer import login, management_tap, query_session

WAYLAND_BUNDLE = Path(os.environ.get("SODA_WAYLAND_BUNDLE", "/tmp/soda-wayland-tools"))
JAPANESE = "日本"


def wayland_env(runtime_dir: Path) -> dict[str, str]:
    env = dict(os.environ)
    bin_dir = WAYLAND_BUNDLE / "usr/bin"
    lib_dirs = [
        str(WAYLAND_BUNDLE / "usr/lib/x86_64-linux-gnu"),
        str(WAYLAND_BUNDLE / "usr/lib"),
    ]
    if bin_dir.is_dir():
        env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
        prev_ld = env.get("LD_LIBRARY_PATH", "")
        env["LD_LIBRARY_PATH"] = ":".join(lib_dirs + ([prev_ld] if prev_ld else []))
        env["XKB_CONFIG_ROOT"] = str(WAYLAND_BUNDLE / "usr/share/X11/xkb")
    env["XDG_RUNTIME_DIR"] = str(runtime_dir)
    env["WLR_BACKENDS"] = "headless"
    env["WLR_LIBINPUT_NO_DEVICES"] = "1"
    env["WLR_RENDERER"] = "pixman"
    env["SWAY_LOG"] = str(runtime_dir / "sway.log")
    for k in ("DISPLAY", "WAYLAND_DISPLAY", "SWAYSOCK", "I3SOCK"):
        env.pop(k, None)
    return env


@contextmanager
def headless_sway(root: Path):
    runtime_dir = root / "xdg-runtime"
    runtime_dir.mkdir(mode=0o700, exist_ok=True)
    cfg = root / "sway.conf"
    cfg.write_text(
        "xwayland disable\n"
        "default_border none\n"
        "output HEADLESS-1 resolution 1280x720\n",
        encoding="utf-8",
    )
    env = wayland_env(runtime_dir)
    sway_bin = shutil.which("sway", path=env["PATH"])
    assert sway_bin, f"sway not found in {env['PATH']}"
    log_path = root / "sway.log"
    with log_path.open("wb") as log_file:
        proc = subprocess.Popen(
            [sway_bin, "-c", str(cfg)],
            env=env,
            stdout=log_file,
            stderr=log_file,
            stdin=subprocess.DEVNULL,
        )
    try:
        def find_wayland_socket():
            assert proc.poll() is None, log_path.read_text(errors="replace")[-3000:]
            socks = sorted(runtime_dir.glob("wayland-*"))
            socks = [s for s in socks if not s.name.endswith(".lock")]
            return socks[0].name if socks else None

        wl_display = None

        def ready():
            nonlocal wl_display
            wl_display = find_wayland_socket()
            return wl_display is not None

        fixture.until(ready)
        env["WAYLAND_DISPLAY"] = wl_display
        yield env
    finally:
        terminate(proc)


def run_wtype(env: dict[str, str], *args: str):
    wtype_bin = shutil.which("wtype", path=env["PATH"])
    assert wtype_bin, f"wtype not found in {env['PATH']}"
    subprocess.run([wtype_bin, *args], env=env, check=True, timeout=10)


def main(soda: Path):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-tui-wayland-") as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / "project"
        project.mkdir(mode=0o700)
        wl_env = stack.enter_context(headless_sway(root))

        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        srv_env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", srv_env, project))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)
        cookie = login(url, token)
        received = project / "received"
        fixture.until(received.is_file)
        tap = stack.enter_context(management_tap(url))
        tap.idle_timeout = 25

        stty_before = root / "stty_before"
        stty_after = root / "stty_after"
        rc_file = root / "tui_rc"
        wrapper = root / "run_foot_tui.sh"
        wrapper.write_text(
            "#!/bin/sh\n"
            f"stty -g > {shlex.quote(str(stty_before))}\n"
            "printf '\\033[>3u'\n"
            f"SODA_SESSION={shlex.quote(query_session(cookie))} "
            f"{shlex.quote(str(soda))} tui --input --url {shlex.quote(tap.url)} --pane {shlex.quote(target[0])}\n"
            "rc=$?\n"
            "printf '\\033[<u'\n"
            f"stty -g > {shlex.quote(str(stty_after))}\n"
            f"printf '%s\\n' \"$rc\" > {shlex.quote(str(rc_file))}\n"
            "exit $rc\n",
            encoding="utf-8",
        )
        wrapper.chmod(0o700)

        foot_bin = shutil.which("foot", path=wl_env["PATH"])
        assert foot_bin, f"foot not found in {wl_env['PATH']}"
        foot_cfg = root / "foot.ini"
        foot_cfg.write_text("[main]\nfont=DejaVu Sans Mono:size=10\n", encoding="utf-8")
        foot_log = root / "foot.log"
        foot_env = dict(wl_env, HOME=str(root), LANG="C.UTF-8", TERM="foot")
        with foot_log.open("wb") as log_file:
            foot_proc = subprocess.Popen(
                [foot_bin, "--config", str(foot_cfg), str(wrapper)],
                env=foot_env,
                stdout=log_file,
                stderr=log_file,
                stdin=subprocess.DEVNULL,
            )
        stack.callback(terminate, foot_proc)

        def tui_ready():
            assert foot_proc.poll() is None, foot_log.read_text(errors="replace")[-3000:]
            return any(
                command.get("method") == "pane_ack"
                and (command["params"]["pane_id"], command["params"]["run_id"]) == target
                for command in tap.commands
            )

        fixture.until(tui_ready)
        time.sleep(0.6)
        before = len(tap.commands)

        # 1. Ordinary key + Ctrl+A under Kitty CSI > 3 u (press + release; release MUST NOT duplicate!)
        run_wtype(wl_env, "a")
        fixture.until(lambda: received.read_bytes() == b"a")
        run_wtype(wl_env, "-M", "ctrl", "-k", "a", "-m", "ctrl")
        fixture.until(lambda: received.read_bytes() == b"a\x01")
        # 2. Functional arrow key under Kitty CSI > 3 u (CSI 1;1:1A + CSI 1;1:3A; release MUST NOT duplicate!)
        run_wtype(wl_env, "-k", "Up")
        fixture.until(lambda: received.read_bytes() == b"a\x01\x1b[A")
        # 3. Japanese UTF-8 text via Wayland virtual keyboard
        run_wtype(wl_env, JAPANESE)
        expected = b"a\x01\x1b[A" + JAPANESE.encode()
        fixture.until(lambda: received.read_bytes() == expected)

        forwarded = requests(tap, before)
        assert b"".join(payload(item) for item in forwarded) == expected, (
            b"".join(payload(item) for item in forwarded), expected
        )
        assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target for item in forwarded)
        print("ok real Wayland Sway + foot (CSI > 3 u) + wtype: ordinary, Ctrl+A (Kitty CSI u), Up arrow (no release dup), and 日本 delivered to real PTY", flush=True)

        # 4. Quit via Ctrl+B q under Kitty CSI > 3 u and verify exact termios restoration
        run_wtype(wl_env, "-M", "ctrl", "-k", "b", "-m", "ctrl", "-d", "80", "q")
        fixture.until(lambda: foot_proc.poll() is not None and rc_file.is_file())
        assert rc_file.read_text().strip() == "0", rc_file.read_text()
        assert stty_before.read_text().strip() == stty_after.read_text().strip(), (
            stty_before.read_text(), stty_after.read_text()
        )
        print("ok real Wayland foot exit restored exact termios state (stty -g match)", flush=True)

        # 5. Remote pane remains live after TUI exit
        connection = WebSocket(url, query_session(operator))
        stack.callback(connection.socket.close)
        connection.subscribe(*target)
        connection.input(*target, b"POST")
        fixture.until(lambda: received.read_bytes() == expected + b"POST")
        print("ok real Wayland smoke passed: same pane stayed live after foot exit", flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <path-to-soda>")
    main(Path(sys.argv[1]).resolve())
