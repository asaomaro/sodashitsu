"""Verify T9.03.extra-linux on real GTK VTE (X11 xclip scrollback copy) and real Wayland Sway + foot (wl-copy with osc52=disabled, Wayland PNG paste, Sixel text fallback, stty -g)."""
from contextlib import ExitStack
import os
from pathlib import Path
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import terminate, x11
from smoke_terminal_ibus_ime import ensure_xvfb_on_path
from smoke_terminal_wayland_input import headless_sway, run_wtype

VTE_TOKEN = "SODA_VTE_COPY_TOKEN_903"
FOOT_TOKEN = "SODA_FOOT_WL_COPY_903"


def make_tiny_png() -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(kind + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0)
    raw = b"\x00" + b"\xff\x00\x00\x00\xff\x00" + b"\x00" + b"\x00\x00\xff\xff\xff\x00"
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def write_inner_shell(path: Path, token: str, ready_file: Path, received_file: Path, emit_sixel: bool):
    sixel_line = r"sys.stdout.buffer.write(b'\x1bPq#0;2;0;0;0#1;2;100;0;0#1~~~\x1b\\\r\n')" if emit_sixel else "pass"
    path.write_text(
        "#!/usr/bin/python3\n"
        "import os, select, sys, termios, tty\n"
        f"os.write(1, b'{token}\\r\\n')\n"
        f"{sixel_line}\n"
        "os.write(1, b'SODA_READY_903\\r\\n')\n"
        "sys.stdout.flush()\n"
        f"open({str(ready_file)!r}, 'wb').write(b'1')\n"
        f"rec = open({str(received_file)!r}, 'ab', buffering=0)\n"
        "fd = sys.stdin.fileno()\n"
        "tty.setraw(fd)\n"
        "while True:\n"
        "    r, _, _ = select.select([fd], [], [], 0.2)\n"
        "    if r:\n"
        "        data = os.read(fd, 4096)\n"
        "        if not data: break\n"
        "        rec.write(data)\n",
        encoding="utf-8",
    )
    path.chmod(0o700)


def run_part_b_wayland_foot(soda: Path):
    with tempfile.TemporaryDirectory(prefix="soda-extra-foot-") as directory, ExitStack() as stack:
        root = Path(directory)
        state_dir = root / "state"
        state_dir.mkdir(mode=0o700)
        wl_env = stack.enter_context(headless_sway(root))
        # Ensure local_source() picks Wayland and strip any parent SODA_* pane env vars
        for k in list(wl_env):
            if k.startswith(("SODA_", "SODASHITSU_", "WSL_", "SSH_")):
                wl_env.pop(k, None)

        ready_file = root / "inner.ready"
        received_file = root / "received.bin"
        received_file.write_bytes(b"")
        inner = root / "inner.py"
        write_inner_shell(inner, FOOT_TOKEN, ready_file, received_file, emit_sixel=True)

        stty_before = root / "stty_before"
        stty_after = root / "stty_after"
        rc_file = root / "tui_rc"
        wrapper = root / "run_foot.sh"
        wrapper.write_text(
            "#!/bin/sh\n"
            f"stty -g > {shlex.quote(str(stty_before))}\n"
            f"SODA_TUI_IMAGES=sixel SHELL={shlex.quote(str(inner))} "
            f"{shlex.quote(str(soda))} --state-dir {shlex.quote(str(state_dir))}\n"
            "rc=$?\n"
            f"stty -g > {shlex.quote(str(stty_after))}\n"
            f"printf '%s\\n' \"$rc\" > {shlex.quote(str(rc_file))}\n"
            "exit $rc\n",
            encoding="utf-8",
        )
        wrapper.chmod(0o700)

        wl_copy = shutil.which("wl-copy", path=wl_env["PATH"])
        wl_paste = shutil.which("wl-paste", path=wl_env["PATH"])
        foot_bin = shutil.which("foot", path=wl_env["PATH"])
        assert wl_copy and wl_paste and foot_bin, (wl_copy, wl_paste, foot_bin)

        # Seed Wayland clipboard with sentinel
        subprocess.run([wl_copy, "SENTINEL_BEFORE"], env=wl_env, check=True, timeout=5)

        foot_cfg = root / "foot.ini"
        # Disable foot's native OSC 52 clipboard writes (selection-target=none) so wl-paste proves wl-copy OS helper wrote the clipboard!
        foot_cfg.write_text("[main]\nfont=DejaVu Sans Mono:size=10\nselection-target=none\n", encoding="utf-8")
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

        fixture.until(lambda: ready_file.is_file() and foot_proc.poll() is None)
        # Wait deterministically until soda has painted and is forwarding input
        def foot_accepting_input():
            run_wtype(wl_env, "x")
            time.sleep(0.15)
            return b"x" in received_file.read_bytes()

        fixture.until(foot_accepting_input)

        # B1: Scrollback copy via wl-copy (foot selection-target=none disables OSC 52)
        run_wtype(wl_env, "-M", "ctrl", "-k", "b", "-m", "ctrl")
        time.sleep(0.15)
        run_wtype(wl_env, "[")
        time.sleep(0.4)
        run_wtype(wl_env, "g")
        time.sleep(0.2)
        run_wtype(wl_env, "V")
        time.sleep(0.2)
        run_wtype(wl_env, "y")

        def clipboard_matches():
            res = subprocess.run([wl_paste, "--no-newline"], env=wl_env, capture_output=True, text=True, timeout=5)
            return res.returncode == 0 and res.stdout == FOOT_TOKEN

        fixture.until(clipboard_matches)
        print("ok Part B1 (Wayland foot selection-target=none): scrollback copy stored exact token via wl-copy", flush=True)

        # B2: Wayland PNG image paste via Ctrl+V
        png_bytes = make_tiny_png()
        before_b2 = len(received_file.read_bytes())
        subprocess.run([wl_copy, "--type", "image/png"], input=png_bytes, env=wl_env, check=True, timeout=5)
        time.sleep(0.3)
        run_wtype(wl_env, "-M", "ctrl", "-k", "v", "-m", "ctrl")

        def png_path_received():
            text = received_file.read_bytes()[before_b2:].decode(errors="replace")
            return ".png" in text

        fixture.until(png_path_received)
        pasted_text = received_file.read_bytes()[before_b2:].decode(errors="replace").strip()
        pasted_path = Path(pasted_text.strip("'\" "))
        assert pasted_path.is_file() and pasted_path.read_bytes() == png_bytes, (pasted_text, pasted_path)
        print("ok Part B2 (Wayland foot): Ctrl+V saved real Wayland PNG and pasted quoted path to PTY", flush=True)

        # B3: Normal PTY input after Sixel text fallback + Ctrl+B q + stty -g match
        run_wtype(wl_env, "OK")
        fixture.until(lambda: received_file.read_bytes().endswith(b"OK"))
        run_wtype(wl_env, "-M", "ctrl", "-k", "b", "-m", "ctrl", "-d", "80", "q")
        fixture.until(lambda: foot_proc.poll() is not None and rc_file.is_file())
        assert rc_file.read_text().strip() == "0", rc_file.read_text()
        assert stty_before.read_text().strip() == stty_after.read_text().strip(), (
            stty_before.read_text(), stty_after.read_text()
        )
        print("ok Part B3 (Wayland foot): Sixel text-fallback preserved PTY input and exact stty -g on exit", flush=True)


def run_part_a_vte_xclip(soda: Path):
    ensure_xvfb_on_path()
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Vte", "2.91")
    from gi.repository import GLib, Gtk, Vte

    with tempfile.TemporaryDirectory(prefix="soda-extra-vte-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root = root / "display"
        state_dir = root / "state"
        display_root.mkdir(mode=0o700)
        state_dir.mkdir(mode=0o700)
        x11_env = stack.enter_context(x11(display_root))
        os.environ.update(x11_env)
        os.environ["GDK_BACKEND"] = "x11"
        for k in list(os.environ):
            if k.startswith(("SODA_", "SODASHITSU_", "SSH_")) or k == "WAYLAND_DISPLAY":
                os.environ.pop(k, None)

        # Seed X11 clipboard with sentinel
        subprocess.run(
            ["xclip", "-selection", "clipboard", "-in"],
            input=b"VTE_SENTINEL",
            env=os.environ,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
            timeout=5,
        )

        ready_file = root / "inner.ready"
        received_file = root / "received.bin"
        received_file.write_bytes(b"")
        inner = root / "inner.py"
        write_inner_shell(inner, VTE_TOKEN, ready_file, received_file, emit_sixel=False)

        stty_before = root / "stty_before"
        stty_after = root / "stty_after"
        wrapper = root / "run_vte.sh"
        wrapper.write_text(
            "#!/bin/sh\n"
            f"stty -g > {shlex.quote(str(stty_before))}\n"
            f"SHELL={shlex.quote(str(inner))} "
            f"{shlex.quote(str(soda))} --state-dir {shlex.quote(str(state_dir))}\n"
            "rc=$?\n"
            f"stty -g > {shlex.quote(str(stty_after))}\n"
            "exit $rc\n",
            encoding="utf-8",
        )
        wrapper.chmod(0o700)

        assert Gtk.init_check()[0]
        window = Gtk.Window(title="Sodashitsu VTE Copy Smoke", default_width=720, default_height=420)
        terminal = Vte.Terminal()
        exits = []
        terminal.connect("child-exited", lambda _t, status: exits.append(os.waitstatus_to_exitcode(status)))
        window.add(terminal)
        window.show_all()
        terminal.grab_focus()

        vte_env = [
            "TERM=xterm-256color",
            "LANG=C.UTF-8",
            f"HOME={root}",
            f"PATH={os.environ['PATH']}",
            f"DISPLAY={x11_env['DISPLAY']}",
            f"XAUTHORITY={x11_env['XAUTHORITY']}",
        ]
        terminal.spawn_async(
            Vte.PtyFlags.DEFAULT, str(root), [str(wrapper)], vte_env,
            GLib.SpawnFlags.DEFAULT, None, None, -1, None, None, None,
        )

        def wait_for(cond):
            def pump():
                while Gtk.events_pending():
                    Gtk.main_iteration_do(False)
                return cond()
            fixture.until(pump)

        try:
            wait_for(lambda: ready_file.is_file() and VTE_TOKEN in (terminal.get_text_format(Vte.Format.TEXT) or ""))
            # Open scrollback browse, jump to top line (g), line-select (V), copy (y -> xclip OS helper)
            terminal.feed_child(b"\x02[")
            wait_for(lambda: "COPY " in (terminal.get_text_format(Vte.Format.TEXT) or ""))
            for ch in (b"g", b"V", b"y"):
                terminal.feed_child(ch)
                for _ in range(4):
                    while Gtk.events_pending():
                        Gtk.main_iteration_do(False)
                    time.sleep(0.04)

            def xclip_matches():
                res = subprocess.run(
                    ["xclip", "-selection", "clipboard", "-out"],
                    env=os.environ,
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                return res.returncode == 0 and res.stdout == VTE_TOKEN

            wait_for(xclip_matches)
            print("ok Part A1 (GTK VTE X11): scrollback copy stored exact token via xclip OS helper", flush=True)

            # Normal PTY input resumes and Ctrl+B q restores stty -g
            terminal.feed_child(b"VTEOK")
            wait_for(lambda: b"VTEOK" in received_file.read_bytes())
            terminal.feed_child(b"\x02q")
            wait_for(lambda: exits == [0])
            assert stty_before.read_text().strip() == stty_after.read_text().strip(), (
                stty_before.read_text(), stty_after.read_text()
            )
            print("ok Part A2 (GTK VTE X11): normal PTY input resumed and exit restored exact stty -g", flush=True)
        finally:
            window.destroy()


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[2] == "--part-a":
        run_part_a_vte_xclip(Path(sys.argv[1]).resolve())
        raise SystemExit(0)
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <path-to-soda>")
    soda = Path(sys.argv[1]).resolve()
    run_part_b_wayland_foot(soda)
    # Run Part A (Xvfb + GTK VTE + xclip) in an isolated user/mount/net/pid namespace
    res = subprocess.run(
        [
            "unshare", "--user", "--map-current-user", "--keep-caps", "--mount",
            "--propagation", "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc",
            sys.executable, str(Path(__file__).resolve()), str(soda), "--part-a",
        ],
        env=dict(os.environ, PYTHONPATH=os.environ.get("PYTHONPATH", "/home/asaomaro/.local/lib/python3.12/site-packages")),
    )
    raise SystemExit(res.returncode)
