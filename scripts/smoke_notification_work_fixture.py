"""Common isolated foreground and model fixtures for notification acceptance."""
import json
import shutil
import time

SESSION = 'fixture-current-notice-work'
SOURCE = '端末の通知要約をテストする'
HEADLINE = '通知要約の確認待ち'


def cli_program(folder):
    model = folder / 'claude'
    model.write_text(f'''#!/usr/bin/python3
import json, pathlib, subprocess, sys, time
folder = pathlib.Path(__file__).parent
args = sys.argv[1:]
prompt = sys.stdin.read()
with (folder / 'runs.jsonl').open('a') as runs:
    runs.write(json.dumps({{'args':args, 'prompt':prompt}}) + '\\n')
if (folder / 'hold').exists():
    child = subprocess.Popen(['/bin/sleep', '45'])
    temporary = folder / 'processes.tmp'
    temporary.write_text(json.dumps([__import__('os').getpid(), child.pid]))
    temporary.rename(folder / 'processes')
    while not (folder / 'release').exists(): time.sleep(.02)
    child.terminate()
    child.wait()
section = {{'text': {SOURCE!r}, 'source_refs':['message:1']}}
output = {{'headline':{HEADLINE!r}, 'sections':{{'purpose':section, 'work':None,
          'verification':None, 'remaining':None, 'decisions':None}},
          'reply_draft':'このまま続けてください。'}}
print(json.dumps({{'result':json.dumps(output), 'session_id':args[args.index('--session-id')+1],
                   'is_error':False}}))
''')
    model.chmod(0o700)


def pane_fixture(folder, cli):
    program = folder / 'claude'
    shutil.copy2('/usr/bin/python3', program)
    script = folder / 'foreground.py'
    script.write_text(f'''
import json, os, pathlib, subprocess, sys
import tty
folder = pathlib.Path(__file__).parent
for event in ({{
    'hook_event_name':'SessionStart', 'session_id':{SESSION!r}, 'source':'startup',
}}, {{
    'hook_event_name':'Notification', 'session_id':{SESSION!r}, 'notification_type':'idle_prompt',
}}):
    subprocess.run([sys.argv[1], 'agent', 'report-hook', '--engine', 'claude'],
                   input=json.dumps(event).encode(), check=True)
tty.setraw(0)
rows = os.get_terminal_size(1).lines
screen = (
    f'\\x1b[?2004h\\x1b[2J\\x1b[{{rows - 3}};1H────────────────'
    f'\\x1b[{{rows - 2}};1H❯ \\x1b[{{rows - 1}};1H────────────────'
    f'\\x1b[{{rows}};3H? for shortcuts\\x1b[{{rows - 2}};3H'
)
os.write(1, screen.encode())
(folder / 'ready').touch()
with (folder / 'input').open('wb', buffering=0) as received:
    while data := os.read(0, 4096):
        received.write(data)
''')
    return [program, script, cli]


def settings(socket, ids, revision, enabled, model='fixture-first'):
    reply = socket.request(next(ids), 'agent_summary_settings_set', {
        'expected_revision': revision, 'settings': {
            'kind': 'claude', 'model': model, 'effort': '', 'notification_summary': enabled, 'auto_update': False,
        },
    })
    return reply['result']['revision']


def result(socket, ids, method, params):
    deadline = time.monotonic() + 5
    while True:
        response = socket.request(next(ids), method, params)
        if (method != 'notification_summary'
                or response.get('error', {}).get('code') != 'capacity'
                or time.monotonic() >= deadline):
            break
        time.sleep(.28)
    assert 'result' in response, response
    return response['result']


def fetch(socket, ids, notice, want):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        value = result(socket, ids, 'notification_summary', notice)
        if value['status'] in want:
            return value
        assert value['status'] in ('waiting', 'summarizing'), value
        time.sleep(.15)
    raise AssertionError(('summary status', want, value))
