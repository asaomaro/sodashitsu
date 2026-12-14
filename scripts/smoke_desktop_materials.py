#!/usr/bin/env python3
"""Isolated X11 + GTK 3 + AT-SPI real E2E smoke test for custom portrait materials (T10.03.materials)."""

import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui


def make_solid_png(width: int, height: int, r: int, g: int, b: int, a: int = 255) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    row = bytes([0] + [r, g, b, a] * width)
    idat = zlib.compress(row * height)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run_cmd(bin_path: Path, args: list[str], env: dict[str, str]):
    return subprocess.run(
        [str(bin_path), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )


def observe_and_close_gtk_window(
    screen,
    bin_path: Path,
    args: list[str],
    env: dict[str, str],
    window_title: str,
    required_names: tuple[str, ...],
) -> None:
    gui.WINDOW = window_title
    proc = subprocess.Popen(
        [str(bin_path), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        frame = screen.observe(proc.pid, window_title, *required_names, "閉じる")
        assert frame["閉じる"].do_action(0), f"failed to click 閉じる on {window_title}"
        rc = proc.wait(timeout=15)
        assert rc == 0, f"{args} exited with {rc}: stderr={proc.stderr.read()}"
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


def main() -> int:
    os.umask(0o077)
    bin_path = (REPO_ROOT / "target" / "release" / "soda-desktop-assistant").resolve(strict=True)
    bin_sha = sha256_file(bin_path)

    with tempfile.TemporaryDirectory(prefix="soda-materials-e2e-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        home = root / "home"
        cfg = root / "xdg-config"
        data = root / "xdg-data"
        state = root / "xdg-state"
        inputs = root / "inputs"
        for d in (home, cfg, data, state, inputs):
            d.mkdir(mode=0o700)

        env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(cfg),
                "XDG_DATA_HOME": str(data),
                "XDG_STATE_HOME": str(state),
                "GDK_BACKEND": "x11",
                "NO_AT_BRIDGE": "0",
                "LANG": "C.UTF-8",
            }
        )

        # 1. Valid PNG import + 0600/0700 permissions + list
        valid_png = inputs / "custom-captain.png"
        valid_png.write_bytes(make_solid_png(120, 160, 40, 150, 220))
        r_imp = run_cmd(bin_path, ["materials", "import", str(valid_png), "--label", "青いカスタム立ち絵"], env)
        assert r_imp.returncode == 0, f"import failed: {r_imp.stderr}"
        meta = json.loads(r_imp.stdout.strip())
        mat_id = meta["id"]
        assert meta["format"] == "png" and meta["width"] == 120 and meta["height"] == 160, meta
        assert meta["label"] == "青いカスタム立ち絵", meta

        store_dir = data / "sodashitsu" / "materials"
        assert (store_dir.stat().st_mode & 0o777) == 0o700
        assert ((store_dir / meta["filename"]).stat().st_mode & 0o777) == 0o600
        index_path = store_dir / "index.json"
        assert (index_path.stat().st_mode & 0o777) == 0o600

        r_list = run_cmd(bin_path, ["materials", "list"], env)
        assert r_list.returncode == 0
        listed = json.loads(r_list.stdout.strip())["materials"]
        assert len(listed) == 1 and listed[0]["id"] == mat_id, listed

        # Associate material with portrait preferences
        r_use = run_cmd(bin_path, ["materials", "use", mat_id], env)
        assert r_use.returncode == 0, r_use.stderr
        desktop_json = cfg / "sodashitsu" / "desktop.json"
        assert desktop_json.is_file()

        index_sha_before = sha256_file(index_path)
        desktop_sha_before = sha256_file(desktop_json)

        # 2. Reject invalid format, corrupt PNG, symlink, and non-existent material association -> state SHA-256 unchanged
        fake_png = inputs / "fake.png"
        fake_png.write_text("not a real png", encoding="utf-8")
        assert run_cmd(bin_path, ["materials", "import", str(fake_png)], env).returncode == 2

        corrupt_png = inputs / "corrupt.png"
        corrupt_png.write_bytes(b"\x89PNG\r\n\x1a\nCORRUPT")
        assert run_cmd(bin_path, ["materials", "import", str(corrupt_png)], env).returncode == 2

        link_png = inputs / "link.png"
        link_png.symlink_to(valid_png)
        assert run_cmd(bin_path, ["materials", "import", str(link_png)], env).returncode == 2

        assert run_cmd(bin_path, ["materials", "use", "nonexistent-material-id"], env).returncode == 2
        assert run_cmd(bin_path, ["materials", "use", "../escape"], env).returncode == 2

        assert sha256_file(index_path) == index_sha_before, "index.json mutated on error!"
        assert sha256_file(desktop_json) == desktop_sha_before, "desktop.json mutated on error!"

        # 3. Launch GTK 3 materials window -> observe controls & close (zero changes)
        screen = gui.Screen()
        observe_and_close_gtk_window(
            screen,
            bin_path,
            ["materials"],
            env,
            "素材の取り込み",
            ("ファイルを取り込む…", "立ち絵に設定", "組み込みに戻す", "削除"),
        )
        assert sha256_file(index_path) == index_sha_before
        assert sha256_file(desktop_json) == desktop_sha_before

        # 4. Launch GTK 3 portrait using saved custom_material -> observe custom label via AT-SPI -> close exit 0
        observe_and_close_gtk_window(
            screen,
            bin_path,
            ["portrait", "--size", "192"],
            env,
            "操舵室の立ち絵",
            ("青いカスタム立ち絵",),
        )

        # 5. Explicit --material ID -> observe custom label -> close exit 0
        observe_and_close_gtk_window(
            screen,
            bin_path,
            ["portrait", "--material", mat_id, "--size", "128"],
            env,
            "操舵室の立ち絵",
            ("青いカスタム立ち絵",),
        )

        # 6. Explicit --character overrides saved custom_material
        observe_and_close_gtk_window(
            screen,
            bin_path,
            ["portrait", "--character", "captain-robot", "--size", "128"],
            env,
            "操舵室の立ち絵",
            ("ロボット船長",),
        )

        # 7. Remove material -> clears association -> portrait safely falls back to built-in default ("女性船長")
        r_rm = run_cmd(bin_path, ["materials", "remove", mat_id], env)
        assert r_rm.returncode == 0, r_rm.stderr
        assert json.loads(run_cmd(bin_path, ["materials", "list"], env).stdout.strip())["materials"] == []
        assert run_cmd(bin_path, ["portrait", "--material", mat_id], env).returncode == 2

        observe_and_close_gtk_window(
            screen,
            bin_path,
            ["portrait", "--size", "128"],
            env,
            "操舵室の立ち絵",
            ("女性船長",),
        )

    print(
        json.dumps(
            {
                "status": "PASS",
                "binarySha256": bin_sha,
                "importedMaterialId": mat_id,
                "permissions": {"dir": "0700", "file": "0600", "index": "0600"},
                "rejectionsPreservedSha256": True,
                "gtkMaterialsWindow": "OK",
                "gtkPortraitSavedMaterial": "OK",
                "gtkPortraitExplicitMaterial": "OK",
                "gtkPortraitCharacterOverride": "OK",
                "gtkPortraitRemovedFallback": "OK",
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
