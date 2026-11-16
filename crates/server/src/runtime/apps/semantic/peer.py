# Private literal NDJSON protocol peer for runtime tests, not a product runtime.
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
def send(value):
    print(json.dumps(value, ensure_ascii=False, separators=(',', ':')), flush=True)
def definitions(replaced=False):
    return {'operations': [{'name': name, 'description': 'Test '+name,
        'input_schema': {'type': 'object', 'const': 18446744073709551615}}
        for name in (['echo', 'hold', 'fail'] if replaced else ['echo', 'hold', 'fail', 'replace'])]}
def finish(call):
    value = {'call_id': call['call_id'], 'ok': call['operation'] != 'fail'}
    if value['ok']:
        value['result'] = {'echo': call['params'], 'run_id': hello['runId']}
    else:
        value['error'] = 'author error\nplain text'
    send({'id': 'result:'+call['call_id'], 'method': 'app.result', 'params': value})
hello = json.loads(sys.stdin.readline())
assert hello['type'] == 'ext.hello' and hello['v'] == 1
assert {'app.register', 'app.result'} <= set(hello['methods'])
assert 'app.call' in hello['events'] and len(hello['events']) == 8
send({'id': 'initial', 'method': 'app.register', 'params': definitions()})
initial = None
pending = {}
calls = []
for line in sys.stdin:
    value = json.loads(line)
    if value['type'] == 'ext.result':
        if value.get('id') == 'initial':
            assert value['ok']
            initial = value['result']
            send({'id': 'same', 'method': 'app.register', 'params': definitions()})
        elif value.get('id') == 'same':
            assert value['ok']
            (root/'registered.json').write_text(json.dumps({'initial': initial, 'same': value['result']}))
        elif str(value.get('id', '')).startswith('replace:'):
            assert value['ok']
            (root/'replacement.json').write_text(json.dumps(value['result']))
            finish(pending.pop(value['id']))
    elif value['type'] == 'app.call':
        calls.append(value)
        (root/'calls.json').write_text(json.dumps(calls))
        if value['operation'] == 'hold':
            continue
        if value['operation'] == 'replace':
            key = 'replace:'+value['call_id']
            pending[key] = value
            send({'id': key, 'method': 'app.register', 'params': definitions(True)})
        else:
            finish(value)
