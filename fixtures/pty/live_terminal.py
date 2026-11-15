"""Owned development fixture for the Rust PTY/continuous terminal smoke."""
import os,signal,tty,fcntl,termios,struct,sys

def write(data):
 while data:data=data[os.write(1,data):]
def exact(count):
 data=b''
 while len(data)<count:
  part=os.read(0,count-len(data))
  if not part:raise RuntimeError('unexpected EOF')
  data+=part
 return data
def response(expected):
 actual=b''
 while not actual.endswith(b'R'):
  actual+=exact(1)
  if len(actual)>32:raise RuntimeError('response exceeded bound')
 if actual!=expected:raise RuntimeError('unexpected native cursor response')
def title(value):write(b'\x1b]2;'+value+b'\x07')

tty.setraw(0)
if len(sys.argv)>1 and sys.argv[1]=="stop":
 title(b"stoppable")
 while True:write(b"paused output\r\n"*1024)
write(b'\x1b[2J\x1b[H'+'あe\u0301🦀'.encode()+b'\xff\x1b[6n')
response(b'\x1b[1;7R')
signal.signal(signal.SIGWINCH,lambda *_:None)
title(b'ready-resize')
assert exact(1)==b'R'
size=struct.unpack('HHHH',fcntl.ioctl(0,termios.TIOCGWINSZ,b'\0'*8))
assert size==(5,17,153,85),size
write(b'\x1b[2J\x1b[H\x1b[5;17H\x1b[6n')
response(b'\x1b[5;17R')
title(b'ready-bulk')
assert exact(1)==b'B'
for _ in range(2048):write(b'bulk stream\r\n'*10) # 266240 bytes, bounded reader queues must backpressure.
write(b'\x1b[2J\x1b[H')
title(b'sync')
write(b'\x1b[?2026hSYNC\x1b[6n')
response(b'\x1b[1;5R') # No further output: the owner must drive the synchronized deadline.
title(b'done')
raise SystemExit(23)
