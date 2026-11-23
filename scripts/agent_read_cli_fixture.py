"""Invoke the installed reader with ordinary authentication and check its output boundary."""
import json
import os
import subprocess


def read(cli, url, cookie, operation, workspace, pane, run, *, expected=0):
    command = [str(cli), "agent", operation, "--url", url, "--workspace", workspace,
               "--pane", pane, "--run", run]
    env = {"PATH": os.defpath, "LANG": "C.UTF-8", "SODA_SESSION": cookie.split("=", 1)[1]}
    process = subprocess.run(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=12)
    assert process.returncode == expected, (operation, process.returncode, process.stderr)
    if expected == 0:
        assert not process.stderr and process.stdout.count(b"\n") == 1
        return json.loads(process.stdout)
    assert not process.stdout and process.stderr.count(b"\n") == 1
    return json.loads(process.stderr)["error"]["name"]
