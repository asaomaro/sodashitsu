"""Run the served Vue and native GTK together on a private Linux display."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from desktop_accessibility import Screen, until

ROOT = Path(__file__).resolve().parents[1]
TEST = "served Vue decisions update the native GTK notification window"


def probe(pid, action=None, label=None):
    screen = Screen()
    if action == "--close":
        button = screen.tree(pid).get("閉じる")
        assert button is not None and button.do_action(0)
    elif action == "--invoke":
        assert label

        def invoke():
            button = screen.tree(pid).get(label)
            return (button is not None
                    and button.get_state_set().contains(screen.atspi.StateType.SENSITIVE)
                    and button.do_action(0))

        until(invoke)
    else:
        print(json.dumps(sorted(name for name in screen.tree(pid) if name), ensure_ascii=False))


def browser(soda, sodactl, desktop):
    from smoke_terminal_clipboard import x11
    inherited = os.environ.copy()
    cache = Path(inherited["HOME"]) / ".cache/ms-playwright"
    with tempfile.TemporaryDirectory(prefix="soda-notice-vue-x11-") as directory:
        root = Path(directory)
        with x11(root) as display:
            environment = {
                **inherited,
                **display,
                "GDK_BACKEND": "x11",
                "NO_AT_BRIDGE": "0",
                "SODA_SERVER_BIN": str(soda),
                "SODA_TEST_SODACTL_BIN": str(sodactl),
                "SODA_TEST_NATIVE_DESKTOP": str(desktop),
                "SODA_TEST_GUI_PYTHON": sys.executable,
            }
            environment.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(cache))
            subprocess.run(
                ["node", "node_modules/@playwright/test/cli.js", "test", "--grep", TEST],
                check=True, cwd=ROOT / "web", env=environment,
            )


if __name__ == "__main__":
    if sys.argv[1] == "--probe":
        probe(int(sys.argv[2]), *sys.argv[3:])
    else:
        paths = [Path(path).resolve(strict=True) for path in sys.argv[1:4]]
        namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net")]
        if len(sys.argv) == 7 and sys.argv[4] == "--isolated":
            assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
            browser(*paths)
        else:
            assert len(sys.argv) == 4
            subprocess.run(
                ["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                 "--net", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                 *(str(path) for path in paths), "--isolated", *namespaces],
                check=True,
            )
