#!/usr/bin/env python3
"""Real Linux X11 + GTK/AT-SPI smoke for T10.01.settings-actions.

Verifies end-to-end:
1. `soda-desktop-assistant settings` edits `デスクトップテーマ` -> `ダーク`, `窓レイヤー` -> `常に手前`,
   `トレイ常駐` -> checked, clicks `保存` and `閉じる` (exit 0).
2. Persisted `desktop.json` (mode 0600) contains `appearance: {"theme":"dark","window_layer":"always_on_top","tray_enabled":true}`.
3. Relaunching `soda-desktop-assistant settings` restores saved values in the GTK controls.
4. Launching `soda-desktop-assistant portrait` renders and closes cleanly (exit 0) with saved
   appearance applied and leaves `desktop.json` unchanged.
5. Negative control: corrupt `appearance.theme = "neon"` in `desktop.json` is fail-closed rejected
   without overwriting `desktop.json`.
"""

import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui

SETTINGS_WINDOW = "操舵室の設定"
PORTRAIT_WINDOW = "操舵室の立ち絵"


def select_combo_item(combo_node, target_label: str) -> None:
    """Select a GTK ComboBoxText menu item by accessible name via AT-SPI."""
    from gi.repository import Atspi

    def walk(node):
        if node is None:
            return
        yield node
        for i in range(node.get_child_count()):
            yield from walk(node.get_child_at_index(i))

    # Open combo popup if needed, or find menu item directly in combo's accessible subtree.
    for node in walk(combo_node):
        if node.get_name() == target_label and node.get_role() == Atspi.Role.MENU_ITEM:
            assert node.do_action(0), f"failed to activate combo item {target_label!r}"
            return
    # Fallback: press combo then walk again
    combo_node.do_action(0)
    time.sleep(0.15)
    for node in walk(combo_node):
        if node.get_name() == target_label and node.get_role() == Atspi.Role.MENU_ITEM:
            assert node.do_action(0), f"failed to activate combo item {target_label!r} after press"
            return
    raise AssertionError(f"combo item {target_label!r} not found under {combo_node.get_name()!r}")


def is_checked(node) -> bool:
    from gi.repository import Atspi
    state_set = node.get_state_set()
    return state_set.contains(Atspi.StateType.CHECKED)


def combo_selected_text(combo_node) -> str:
    from gi.repository import Atspi

    def walk(node):
        if node is None:
            return
        yield node
        for i in range(node.get_child_count()):
            yield from walk(node.get_child_at_index(i))

    sel = combo_node.get_selection_iface()
    if sel is not None and sel.get_n_selected_children() > 0:
        chosen = sel.get_selected_child(0)
        if chosen is not None and chosen.get_name():
            return chosen.get_name()
    for node in walk(combo_node):
        if node.get_role() == Atspi.Role.MENU_ITEM:
            st = node.get_state_set()
            if st.contains(Atspi.StateType.SELECTED) or st.contains(Atspi.StateType.CHECKED):
                return node.get_name()
        if node.get_role() == Atspi.Role.MENU:
            msel = node.get_selection_iface()
            if msel is not None and msel.get_n_selected_children() > 0:
                chosen = msel.get_selected_child(0)
                if chosen is not None and chosen.get_name():
                    return chosen.get_name()
    return combo_node.get_name() or ""


def wait_for_file(path: Path, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file() and path.stat().st_size > 0:
            return
        time.sleep(0.1)
    raise AssertionError(f"file {path} was not written within {timeout}s")


def wait_status_contains(screen, pid: int, needle: str, timeout: float = 10.0) -> str:
    deadline = time.monotonic() + timeout
    last_keys: list[str] = []
    while time.monotonic() < deadline:
        tree = screen.tree(pid)
        last_keys = list(tree.keys())
        for k in last_keys:
            if needle in k:
                return k
        time.sleep(0.1)
    raise AssertionError(f"no label containing {needle!r}; observed={last_keys!r}")


def spawn_assistant(assistant_bin: Path, env: dict, args: list[str]):
    return subprocess.Popen(
        [str(assistant_bin), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def main() -> None:
    os.umask(0o077)
    assistant_bin = (REPO_ROOT / "target" / "release" / "soda-desktop-assistant").resolve(strict=True)
    assert os.environ.get("DISPLAY"), "DISPLAY must be set (e.g. DISPLAY=:98 dbus-run-session -- ...)"

    base_env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k != "WAYLAND_DISPLAY"
    }
    base_env["GDK_BACKEND"] = "x11"
    base_env["GTK_MODULES"] = "gail:atk-bridge"
    base_env["NO_AT_BRIDGE"] = "0"

    screen = gui.Screen()

    with tempfile.TemporaryDirectory(prefix="soda-settings-actions-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        home = root / "home"
        cfg = root / "xdg-config"
        home.mkdir(mode=0o700)
        cfg.mkdir(mode=0o700)
        env = dict(base_env)
        env["HOME"] = str(home)
        env["XDG_CONFIG_HOME"] = str(cfg)
        desktop_json = cfg / "sodashitsu" / "desktop.json"

        # 1. Edit theme=dark, window_layer=always_on_top, tray_enabled=true and save
        gui.WINDOW = SETTINGS_WINDOW
        proc = spawn_assistant(assistant_bin, env, ["settings"])
        try:
            nodes = screen.observe(proc.pid, SETTINGS_WINDOW, "デスクトップテーマ", "窓レイヤー", "トレイ常駐", "保存", "閉じる")
            select_combo_item(nodes["デスクトップテーマ"], "ダーク")
            select_combo_item(nodes["窓レイヤー"], "常に手前")
            if not is_checked(nodes["トレイ常駐"]):
                assert nodes["トレイ常駐"].do_action(0)
            assert nodes["保存"].do_action(0)
            wait_for_file(desktop_json)
            saved_msg = wait_status_contains(screen, proc.pid, "保存しました")
            assert nodes["閉じる"].do_action(0)
            rc1 = proc.wait(timeout=15)
            assert rc1 == 0, f"settings exited {rc1}: {proc.stderr.read()}"
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)

        mode = stat.S_IMODE(desktop_json.stat().st_mode)
        assert mode == 0o600, f"expected desktop.json mode 0600, got {oct(mode)}"
        doc = json.loads(desktop_json.read_text(encoding="utf-8"))
        assert doc.get("appearance") == {
            "theme": "dark",
            "window_layer": "always_on_top",
            "tray_enabled": True,
        }, doc
        before_bytes = desktop_json.read_bytes()

        # 2. Reopen settings and verify persisted values are restored
        gui.WINDOW = SETTINGS_WINDOW
        proc2 = spawn_assistant(assistant_bin, env, ["settings"])
        try:
            nodes2 = screen.observe(proc2.pid, SETTINGS_WINDOW, "デスクトップテーマ", "窓レイヤー", "トレイ常駐", "閉じる")
            assert is_checked(nodes2["トレイ常駐"]), "tray_enabled was not restored as checked"
            restored_theme = combo_selected_text(nodes2["デスクトップテーマ"])
            restored_layer = combo_selected_text(nodes2["窓レイヤー"])
            assert "ダーク" in restored_theme, f"expected ダーク, got {restored_theme!r}"
            assert "常に手前" in restored_layer, f"expected 常に手前, got {restored_layer!r}"
            assert nodes2["閉じる"].do_action(0)
            rc2 = proc2.wait(timeout=15)
            assert rc2 == 0, f"reopened settings exited {rc2}"
        finally:
            if proc2.poll() is None:
                proc2.kill()
                proc2.wait(timeout=5)

        # 3. Open portrait window with saved appearance applied; verify exit 0 and desktop.json untouched
        gui.WINDOW = PORTRAIT_WINDOW
        proc3 = spawn_assistant(assistant_bin, env, ["portrait"])
        try:
            nodes3 = screen.observe(proc3.pid, PORTRAIT_WINDOW, "閉じる")
            assert nodes3["閉じる"].do_action(0)
            rc3 = proc3.wait(timeout=15)
            assert rc3 == 0, f"portrait exited {rc3}"
        finally:
            if proc3.poll() is None:
                proc3.kill()
                proc3.wait(timeout=5)
        assert desktop_json.read_bytes() == before_bytes, "portrait unexpectedly modified desktop.json"

        # 4. Negative control: invalid appearance.theme = "neon" fails closed without overwriting desktop.json
        corrupt = json.dumps({"schema": 1, "appearance": {"theme": "neon"}}) + "\n"
        desktop_json.write_text(corrupt, encoding="utf-8")
        os.chmod(desktop_json, 0o600)

        gui.WINDOW = SETTINGS_WINDOW
        proc4 = spawn_assistant(assistant_bin, env, ["settings"])
        try:
            nodes4 = screen.observe(proc4.pid, SETTINGS_WINDOW, "閉じる")
            err_msg = wait_status_contains(screen, proc4.pid, "形式")
            assert nodes4["閉じる"].do_action(0)
            rc4 = proc4.wait(timeout=15)
            assert rc4 == 0, f"corrupt settings exited {rc4}"
        finally:
            if proc4.poll() is None:
                proc4.kill()
                proc4.wait(timeout=5)
        assert desktop_json.read_text(encoding="utf-8") == corrupt, "invalid desktop.json was overwritten"

        print(
            json.dumps(
                {
                    "ok": True,
                    "saved_msg": saved_msg,
                    "persisted_appearance": doc["appearance"],
                    "desktop_json_mode": oct(mode),
                    "restored_theme": restored_theme,
                    "restored_layer": restored_layer,
                    "restored_tray_checked": True,
                    "portrait_rc": rc3,
                    "corrupt_fail_closed_msg": err_msg,
                    "corrupt_preserved": True,
                },
                ensure_ascii=False,
                indent=2,
            )
        )


if __name__ == "__main__":
    main()
