import base64, io, json, os, pathlib, struct, subprocess, sys, time, wave
config = json.loads(sys.stdin.readline())
directory = pathlib.Path(config['dataDir'])
mode = (directory / 'mode').read_text()
inference = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'],
    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
(directory / 'pids').write_text(f'{os.getpid()} {inference.pid}')
if mode == 'starting':
    time.sleep(60)
print(json.dumps({'ready':True,'version':config['version'],'gpu':False}), flush=True)
packet = json.loads(sys.stdin.readline())
(directory / 'requested').write_text(packet['id'])
if mode == 'in-flight':
    time.sleep(60)
if mode == 'lease-only':
    assert sys.stdin.readline() == ''
    inference.terminate()
    inference.wait()
    (directory / 'lease-closed').touch()
    sys.exit(0)
if mode == 'oversized':
    print('x' * (16 * 1024 * 1024 + 8192), flush=True)
    time.sleep(60)
audio = io.BytesIO()
with wave.open(audio, 'wb') as wav:
    wav.setparams((1, 2, 24000, 0, 'NONE', 'not compressed'))
    wav.writeframes(struct.pack('<h', 1000) * (256 * 1024 if mode == 'blocked-output' else 8))
result = {'kind':'bytes','mime':'audio/wav','base64':base64.b64encode(audio.getvalue()).decode()}
reply = json.dumps({'id': '00000000-0000-4000-8000-000000000001' if mode == 'wrong-id' else packet['id'],
    'ok':True,'result':result})
if mode == 'partial':
    print(reply, end='', flush=True)
    sys.exit(0)
print(reply, flush=True)
line = sys.stdin.readline()
if line:
    assert json.loads(line) == {'shutdown':True}
inference.terminate()
inference.wait()
