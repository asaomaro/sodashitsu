"""Read the waiting window through the current test display's accessibility tree."""
import time

WINDOW = "操舵室の待機通知"


def until(predicate):
    end = time.monotonic() + 8
    while not predicate():
        assert time.monotonic() < end, "GTK accessibility deadline"
        time.sleep(0.02)


class Screen:
    def __init__(self):
        import gi
        gi.require_version("Atspi", "2.0")
        from gi.repository import Atspi
        self.atspi = Atspi
        assert Atspi.init() == 0

    def tree(self, pid):
        def children(node):
            if node is None:
                return
            yield node
            for index in range(node.get_child_count()):
                yield from children(node.get_child_at_index(index))

        # GTK can dispose a row while AT-SPI traverses it.
        try:
            desktop = self.atspi.get_desktop(0)
            window = next(
                node for node in children(desktop)
                if node.get_name() == WINDOW and node.get_process_id() == pid
                and node.get_role() in (
                    self.atspi.Role.FRAME,
                    self.atspi.Role.DIALOG,
                    self.atspi.Role.ALERT,
                    self.atspi.Role.WINDOW,
                )
            )
            return {item.get_name(): item for item in children(window)}
        except (StopIteration, RuntimeError, AttributeError):
            return {}

    def observe(self, pid, *names, absent=()):
        frame = {}

        def check():
            nonlocal frame
            frame = self.tree(pid)
            return all(name in frame for name in names) and all(name not in frame for name in absent)

        try:
            until(check)
        except AssertionError as error:
            raise AssertionError(f"expected {names!r} and absence of {absent!r}; observed {list(frame)!r}") from error
        return frame

    def close(self, child):
        button = self.observe(child.pid, WINDOW, "閉じる")["閉じる"]
        assert button.get_n_actions() > 0 and button.do_action(0)
        stdout, stderr = child.communicate(timeout=5)
        assert child.returncode == 0 and not stdout and not stderr, (child.returncode, stdout, stderr)
        until(lambda: WINDOW not in self.tree(child.pid))
