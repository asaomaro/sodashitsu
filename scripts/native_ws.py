"""Small bounded current-protocol client for isolated process smoke tests."""
import base64, hashlib, json, secrets, socket, struct, urllib.parse


def buffered_frames(buffer, maximum=4 * 1024 * 1024 + 8192):
 """Consume complete frames from an isolated test connection."""
 while len(buffer) >= 2:
  opcode, mask, size = buffer[0] & 15, bool(buffer[1] & 128), buffer[1] & 127
  start = 2
  if size >= 126:
   start += 2 if size == 126 else 8
   if len(buffer) < start:
    return
   size = int.from_bytes(buffer[2:start], 'big')
  content = start + (4 if mask else 0)
  assert size <= maximum
  if len(buffer) < content + size:
   return
  data = bytes(buffer[content:content + size])
  if mask:
   key = buffer[start:content]
   data = bytes(byte ^ key[index % 4] for index, byte in enumerate(data))
  del buffer[:content + size]
  yield opcode, data


def buffered_text_frames(buffer, maximum=4 * 1024 * 1024 + 8192):
 """Consume complete text frames from the isolated bridge trace."""
 for opcode, data in buffered_frames(buffer, maximum):
  if opcode == 1:
   yield json.loads(data)

class WebSocket:
 def __init__(self,url,session,context=None,path="/api/v1/ws",forwarded=None):
  endpoint=urllib.parse.urlsplit(url)
  self.socket=socket.create_connection((endpoint.hostname,endpoint.port),timeout=4)
  if context is not None:self.socket=context.wrap_socket(self.socket,server_hostname=endpoint.hostname)
  key=base64.b64encode(secrets.token_bytes(16)).decode()
  request=(f'GET {path} HTTP/1.1\r\nHost: {endpoint.netloc}\r\nOrigin: {url}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: soda.v1\r\nCookie: soda_rust_session={session}\r\n\r\n')
  if forwarded is not None: request=request[:-2]+f'Forwarded: {forwarded}\r\n\r\n'
  self.socket.sendall(request.encode());headers=b''
  while not headers.endswith(b'\r\n\r\n'):
   assert len(headers)<16384;headers+=self.exact(1)
  lines=headers.decode().split('\r\n');assert lines[0].startswith('HTTP/1.1 101 ')
  fields={k.lower():v.strip() for k,v in (line.split(':',1) for line in lines[1:] if ':' in line)}
  expected=base64.b64encode(hashlib.sha1((key+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
  assert fields['sec-websocket-accept']==expected and fields['sec-websocket-protocol']=='soda.v1'
  opcode,data=self.frame();welcome=json.loads(data);assert opcode==1 and welcome['event']=='welcome'
  self.connection=welcome['connection_id'];self.rows={};self.pending=None;self.view=None;self.sequence=None
 def exact(self,count):
  result=b''
  while len(result)<count:
   part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
  return result
 def send(self, opcode, payload, *, maximum=16*1024):
  length = len(payload)
  assert length <= maximum
  mask = secrets.token_bytes(4)
  if length < 126:
   header = bytes([0x80 | opcode, 0x80 | length])
  elif length <= 65535:
   header = bytes([0x80 | opcode, 0x80 | 126]) + struct.pack('!H', length)
  else:
   header = bytes([0x80 | opcode, 0x80 | 127]) + struct.pack('!Q', length)
  self.socket.sendall(header + mask + bytes(byte ^ mask[index % 4]
                                          for index, byte in enumerate(payload)))
 def frame(self):
  header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
  length=header[1]&127
  if length==126:length=struct.unpack('!H',self.exact(2))[0]
  elif length==127:length=struct.unpack('!Q',self.exact(8))[0]
  assert length<=4*1024*1024+8192
  return header[0]&15,self.exact(length)
 def event(self):
  opcode,data=self.frame();assert opcode==1
  event=json.loads(data)
  if event.get('event')=='terminal_begin':
   assert self.pending is None and event['base_sequence']==self.sequence
   self.pending=(event,{})
  elif event.get('event')=='terminal_rows':
   assert self.pending and event['sequence']==self.pending[0]['sequence']
   self.pending[1].update((row['key'],row) for row in event['rows'])
  elif event.get('event')=='terminal_commit':
   assert self.pending and event['sequence']==self.pending[0]['sequence']
   header,new=self.pending;self.rows.update(new)
   keys=header['normal']['lines']+header['alternate']['lines'];self.rows={key:self.rows[key] for key in keys}
   self.view=header;self.sequence=event['sequence'];self.pending=None
   self.send(1,json.dumps({'id':0,'method':'pane_ack','params':{'pane_id':event['pane_id'],'run_id':event['run_id'],'sequence':event['sequence']}}).encode())
  return event
 def request(self,id,method,params=None,*,maximum=16*1024):
  request={'id':id,'method':method}
  if params is not None:request['params']=params
  self.send(1,json.dumps(request).encode(),maximum=maximum)
  while True:
   event=self.event()
   if event.get('id')==id:return event
 def state(self):return self.request(1,'state_read')['result']
 def input(self,pane,run,data):
  encoded=base64.urlsafe_b64encode(data).rstrip(b'=').decode('ascii')
  return self.request(3,'pane_input',{'pane_id':pane,'run_id':run,'data_base64':encoded})['result']
 def subscribe(self,pane,run):
  assert self.request(2,'pane_subscribe',{'pane_id':pane,'run_id':run})['result']['subscribed']
 def text(self):
  if self.view is None:return ''
  buffer='alternate' if self.view['alternate_active'] else 'normal'
  return '\n'.join(self.rows[key]['text'] for key in self.view[buffer]['lines'])
 def closed(self):
  try:
   while True:
    opcode,data=self.frame()
    if opcode==8:
     try:self.send(8,data)
     except OSError:pass
     break
    assert opcode==1
  finally:self.socket.close()
 def close(self):
  self.send(8,struct.pack('!H',1000));self.closed()
