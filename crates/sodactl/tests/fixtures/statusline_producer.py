#!/usr/bin/env python3
"""Private real-process fixture: python3 producer_fixture.py /absolute/path/to/sodactl."""
import base64
import json
import os
from pathlib import Path
import shlex
import signal
import socket
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1])
assert binary.is_absolute()

def original(command):
    value = None if command is None else {'type': 'command', 'command': command}
    raw = json.dumps({'version': 1, 'source': 'inline', 'original': value}, separators=(',', ':')).encode()
    return base64.urlsafe_b64encode(raw).decode().rstrip('=')

with tempfile.TemporaryDirectory(prefix='statusline-producer-') as root:
    directory = Path(root)
    directory.chmod(0o700)
    state = directory / 'state.json'
    def run(command, data):
        return subprocess.run([binary, 'statusline-run', '--original', original(command), '--state', state],
                              input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              env={'HOME': root, 'PATH': '/usr/bin:/bin'}, timeout=12)
    # The receiver has no pane credentials: report failure must stay silent.
    payload = b'x' * (2 * 1024 * 1024) + b'end'
    code = 'import sys;d=sys.stdin.buffer.read();sys.stdout.buffer.write(d);sys.stderr.write("saved");sys.exit(7)'
    outcome = run('/usr/bin/python3 -c ' + shlex.quote(code), payload)
    assert outcome.returncode == 7 and outcome.stdout == payload and outcome.stderr == b'saved'
    # A Node-style socketpair stdin cannot be reopened through /proc/self/fd/0.
    reader, writer = socket.socketpair()
    try:
        process = subprocess.Popen([binary, 'statusline-run', '--original', original('cat'), '--state', state],
                                   stdin=reader, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   env={'HOME':root, 'PATH':'/usr/bin:/bin'})
        reader.close()
        raw = b'socketpair\0bytes\n'
        writer.sendall(raw)
        writer.shutdown(socket.SHUT_WR)
        stdout, stderr = process.communicate(timeout=5)
        assert process.returncode == 0 and stdout == raw and stderr == b''
    finally:
        reader.close()
        writer.close()

    # A detached descendant may retain the read end after the shell exits.
    # The wrapper must stop its pump; the fixture owns and kills the holder.
    holder = directory / 'detached-holder'
    script = ('import subprocess,sys; '
              'p=subprocess.Popen(["/usr/bin/sleep","60"],start_new_session=True, '
              'stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); '
              'open(sys.argv[1],"w").write(str(p.pid))')
    command = '/usr/bin/python3 -c ' + shlex.quote(script) + ' ' + shlex.quote(str(holder))
    try:
        result = run(command, payload)
        assert result.returncode == 0 and holder.exists()
    finally:
        if holder.exists():
            try:
                os.kill(int(holder.read_text()), signal.SIGKILL)
            except ProcessLookupError:
                pass
    outcome = run(None, b'{"session_id":"invalid"}')
    assert outcome.returncode == 0 and outcome.stdout == b'' and outcome.stderr == b''
    state.write_text(json.dumps({'version':1, 'original_command':'cat', 'original_value_text':None,
                                 'original_file_base64':None, 'installed_text':'fixture'}))
    state.chmod(0o600)
    sidecar = base64.urlsafe_b64encode(b'{"version":1,"source":"sidecar"}').decode().rstrip('=')
    result = subprocess.run([binary, 'statusline-run', '--original', sidecar, '--state', state],
                            input=b'raw\0bytes\n', stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            env={'HOME':root, 'PATH':'/usr/bin:/bin'}, timeout=12)
    assert result.returncode == 0 and result.stdout == b'raw\0bytes\n' and result.stderr == b''
    for sig, name in [(signal.SIGTERM, 'TERM'), (signal.SIGINT, 'INT'), (signal.SIGHUP, 'HUP')]:
        marker = directory / f'child-{name}'
        command = f'trap "" {name}; sleep 60 & echo $! > ' + shlex.quote(str(marker)) + '; wait'
        process = subprocess.Popen([binary, 'statusline-run', '--original', original(command), '--state', state],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   env={'HOME':root, 'PATH':'/usr/bin:/bin'})
        process.stdin.close()
        end = time.monotonic() + 5
        while not marker.exists() and time.monotonic() < end:
            time.sleep(.01)
        assert marker.exists()
        child = int(marker.read_text())
        os.kill(process.pid, sig)
        assert process.wait(timeout=5) == 128 + sig
        # A zombie is no longer running; its parent is responsible for reaping it.
        stat = Path(f'/proc/{child}/stat')
        if stat.exists():
            assert stat.read_text().rsplit(')', 1)[1].strip().startswith('Z')
