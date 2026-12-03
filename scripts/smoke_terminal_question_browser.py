"""JSON-lines bridge for two actual default TUI PTYs against a browser fixture server."""
import base64
from contextlib import ExitStack
import json
import os
from pathlib import Path
import select
import sys
import threading
import time

from smoke_terminal_default_launch import outer
from smoke_terminal_input import start_probe
from smoke_terminal_viewer import OPEN, resize, screen


def main():
    soda, root = sys.argv[1:]
    root = Path(root)
    env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "XDG_STATE_HOME": str(root),
           "TERM": "xterm-256color", "LANG": "C.UTF-8"}
    with ExitStack() as stack:
        terminals = []
        for index in range(2):
            terminal, _ = stack.enter_context(outer(soda, [], root / f"browser-tui-{index}.pid", root, env))
            resize(terminal.fd, 100, 30)
            os.write(terminal.fd, b"\n")
            start = start_probe(terminal)
            terminal.until(OPEN, start)
            terminals.append(terminal)
        # Drain both PTYs continuously: a busy pane's terminal redraws can fill
        # the kernel buffer and otherwise block that TUI before its question paint.
        condition = threading.Condition()
        stopped = threading.Event()
        reader_error = []
        def drain():
            try:
                while not stopped.is_set():
                    ready, _, _ = select.select([item.fd for item in terminals], [], [], .1)
                    for fd in ready:
                        data = os.read(fd, 65536)
                        if not data:
                            raise RuntimeError(f"PTY {next(i for i, t in enumerate(terminals) if t.fd == fd)} closed")
                        with condition:
                            next(item for item in terminals if item.fd == fd).record(data)
                            condition.notify_all()
            except Exception as error:
                with condition:
                    reader_error.append(str(error))
                    condition.notify_all()
        reader = threading.Thread(target=drain, daemon=True)
        reader.start()
        def snapshot(index):
            with condition:
                return bytes(terminals[index].data)
        def diagnostics():
            reports = []
            for index in range(len(terminals)):
                data = snapshot(index)
                try:
                    rendered = screen(data, (100, 30))["lines"]
                except Exception as error:
                    rendered = [f"screen decode failed: {error}"]
                reports.append({"terminal": index, "bytes": len(data), "screen": rendered,
                                "tail": repr(data[-4000:])})
            return reports
        try:
            print(json.dumps({"ready": True}), flush=True)
            for line in sys.stdin:
                try:
                    request = json.loads(line)
                    index = request.get("terminal", 0)
                    terminal = terminals[index]
                    command = request["command"]
                    if command == "write":
                        os.write(terminal.fd, base64.b64decode(request["data"], validate=True))
                        result = True
                    elif command == "wait":
                        marker = request["text"].encode()
                        after = request.get("after", 0)
                        deadline = time.monotonic() + 8
                        with condition:
                            while terminal.data.find(marker, after) < 0:
                                remaining = deadline - time.monotonic()
                                if reader_error:
                                    raise RuntimeError(f"PTY reader: {reader_error[0]}")
                                if remaining <= 0:
                                    raise TimeoutError(f"terminal {index} did not draw {request['text']!r} after byte {after}")
                                condition.wait(remaining)
                            result = len(terminal.data)
                    elif command == "screen":
                        result = screen(snapshot(index), (100, 30))["lines"]
                    elif command == "close":
                        print(json.dumps({"result": True}), flush=True)
                        break
                    else:
                        raise ValueError("unknown bridge command")
                    print(json.dumps({"result": result}, ensure_ascii=False), flush=True)
                except Exception as error:
                    print(json.dumps({"error": str(error), "diagnostics": diagnostics()}, ensure_ascii=False), flush=True)
        finally:
            stopped.set()
            reader.join(timeout=1)


if __name__ == "__main__":
    main()
