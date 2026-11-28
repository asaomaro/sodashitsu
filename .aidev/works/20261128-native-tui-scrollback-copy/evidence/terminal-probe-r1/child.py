
import base64,json,os,re,select,sys,termios,time,tty
from pathlib import Path
root=Path(sys.argv[1]); payload=sys.argv[2]
modes=[9,1000,1001,1002,1003,1005,1006,1015,1016]
original=termios.tcgetattr(0); result={'product_started':False}
def query():
    os.write(1,b''.join(f'\x1b[?{n}$p'.encode() for n in modes))
    raw=b''; deadline=time.monotonic()+2
    while time.monotonic()<deadline:
        ready,_,_=select.select([0],[],[],max(0,deadline-time.monotonic()))
        if not ready: break
        raw+=os.read(0,4096)
        values={int(n):int(v) for n,v in re.findall(rb'\x1b\[\?(\d+);(\d+)\$y',raw)}
        if len(values)==len(modes): break
    return {str(n):v for n,v in values.items()}
try:
    tty.setraw(0)
    before=query(); result['before']=before
    assert before['1002']==2 and before['1006']==2,before
    os.write(1,b'\x1b[?1002h\x1b[?1006h')
    enabled=query(); result['enabled']=enabled
    assert enabled['1002']==1 and enabled['1006']==1,enabled
    os.write(1,b'\x1b]52;c;'+base64.b64encode(payload.encode())+b'\x07')
    (root/'ready').touch()
    deadline=time.monotonic()+10
    while not (root/'finish').exists():
        assert time.monotonic()<deadline,'parent clipboard deadline'
        time.sleep(.01)
finally:
    os.write(1,b'\x1b[?1002l\x1b[?1006l')
    try: result['after']=query()
    finally: termios.tcsetattr(0,termios.TCSANOW,original)
    result['termios_restored']=termios.tcgetattr(0)==original
    (root/'result.json').write_text(json.dumps(result,indent=2)+'\n')
