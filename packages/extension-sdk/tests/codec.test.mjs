import test from 'node:test';
import assert from 'node:assert/strict';
import { inspect } from 'node:util';
import { SdkError } from '../src/index.mjs';
import { encodeJSON,parseJSON,MAX_DEPTH,MAX_NODES } from '../src/json.mjs';
import { CHUNK_BYTES,READ_BYTES,WRITE_BYTES,Framer,decodeHostLine,requestLine,uuid } from '../src/wire.mjs';
const raw=value=>Buffer.from(JSON.stringify(value));
const rejects=(fn,kind='Protocol')=>assert.throws(fn,error=>error instanceof SdkError&&error.kind===kind);
function hello(){return {type:'ext.hello',v:1,runId:'9909396f-0463-4099-82af-95ac6815ec65',extension:{id:'test',scope:'user'},allow:[],onUnresponsive:'pass',methods:['ext.features','ext.panes'],events:['ext.hello','ext.result','ext.error','ext.dropped','ext.panes'],display:{features:[],scriptEnabled:false,limits:{}},limits:{lineBytes:4194304,requestsPerSec:50,inputBytesPerSec:2097152,outQueueLines:512,displays:16,displayBytes:8388608}};}

test('standard values preserve Unicode, keys, i64/u64 and finite float bits',()=>{
  const value=JSON.parse('{"__proto__":{"x":7},"$serde_json::private::RawValue":"{}","text":"日本語😀\\n\\r\\t\\u0000\\\"\\\\","values":[0.5544344855730212,1.7976931348623157e308,5e-324]}');
  value.large=[18446744073709551615n,-9223372036854775808n,-0];
  assert.deepEqual(parseJSON(encodeJSON(value)),value);
  assert.equal(Object.hasOwn(parseJSON(encodeJSON(value)),'__proto__'),true);
  assert.equal(Object.is(parseJSON(Buffer.from('-0.0')),-0),true);
});
test('duplicate decoded keys, nonstandard scalars, encoding and syntax fail without payload diagnostics',()=>{
  for(const text of ['', 'NaN','Infinity','1e400','0 0','01','+1','{"a":1,"\\u0061":2}','{"data":{"secret":0,"secret":1}}','[0,]','{"a":1,}','"\\ud800"','"\\udc00"','\ufeff{}','"private-value\n"']){
    let error;try{parseJSON(Buffer.from(text));}catch(caught){error=caught;}
    assert(error instanceof SdkError,text);assert.equal(error.kind,'Protocol');
    assert(!`${error} ${error.stack} ${inspect(error)} ${JSON.stringify(error)}`.includes('private-value'));
  }
  rejects(()=>parseJSON(Uint8Array.of(255)));
  assert.equal(parseJSON(Buffer.from('"\\ud83d\\ude00"')),'😀');
});
test('outbound input rejects non-JSON values and never invokes getters, toJSON or proxy traps',()=>{
  let invoked=0;
  const getter=Object.defineProperty({},'value',{enumerable:true,get(){invoked++;throw Error('private-getter');}});
  const custom={toJSON(){invoked++;throw Error('private-toJSON');}};
  const proxy=new Proxy({},{getPrototypeOf(){invoked++;throw Error('private-proxy');},ownKeys(){invoked++;return [];}});
  const revoked=Proxy.revocable({},{});revoked.revoke();
  const cycle={};cycle.self=cycle;
  for(const value of [undefined,Symbol(),()=>{},NaN,Infinity,'\ud800',18446744073709551616n,-9223372036854775809n,new Date(),Buffer.from('x'),new Map(),JSON.rawJSON('1'),getter,custom,proxy,revoked.proxy,cycle,Array(1),{value:undefined},{[Symbol()]:1}])rejects(()=>encodeJSON(value),'InvalidInput');
  rejects(()=>requestLine('ext.panes',proxy),'InvalidInput');
  rejects(()=>requestLine('ext.panes',revoked.proxy),'InvalidInput');
  assert.equal(invoked,0);
  const shared={ok:true};assert.deepEqual(parseJSON(encodeJSON([shared,shared])),[{ok:true},{ok:true}]);
});
function nested(count){let value=null;for(let i=0;i<count;i++)value=[value];return value;}
test('depth and node budgets stop before parsing invalid large tails',()=>{
  const exact=nested(MAX_DEPTH-1);assert.deepEqual(parseJSON(encodeJSON(exact)),exact);
  rejects(()=>encodeJSON(nested(MAX_DEPTH)),'ObservationLimit');
  rejects(()=>parseJSON(raw(nested(MAX_DEPTH))),'ObservationLimit');
  assert.equal(parseJSON(encodeJSON(Array(MAX_NODES-1).fill(null))).length,MAX_NODES-1);
  rejects(()=>encodeJSON(Array(MAX_NODES).fill(null)),'ObservationLimit');
  rejects(()=>parseJSON(Buffer.from('['+'0,'.repeat(MAX_NODES)+'private-invalid-tail')),'ObservationLimit');
});
test('directional exact byte budgets stay separate',()=>{
  const exact=encodeJSON('x'.repeat(WRITE_BYTES-2));assert.equal(exact.length,WRITE_BYTES);
  rejects(()=>encodeJSON('x'.repeat(WRITE_BYTES-1)),'ObservationLimit');
  const input=Buffer.alloc(READ_BYTES,32);input[0]=48;
  assert.equal(parseJSON(input),0);
  rejects(()=>parseJSON(Buffer.concat([input,Buffer.from(' ')])),'ObservationLimit');
  rejects(()=>encodeJSON('x'.repeat(100),10),'ObservationLimit');
});
test('current hello is strict immutable metadata with user and project scope',()=>{
  const metadata=decodeHostLine(raw(hello()));assert.equal(metadata.kind,'hello');assert.equal(metadata.value.extension.scope,'user');
  assert(Object.isFrozen(metadata.value));assert(Object.isFrozen(metadata.value.methods));
  const project=hello();project.extension={id:'project',scope:'project',root:'/tmp/sdk'};
  assert.equal(decodeHostLine(raw(project)).value.extension.root,'/tmp/sdk');
  for(const [key,value]of [['v',2],['extra',1],['runId','9909396F-0463-4099-82AF-95AC6815EC65'],['methods',[]],['allow',['unknown']],['extension',{id:'test',scope:'project'}]]){
    const invalid=hello();invalid[key]=value;rejects(()=>decodeHostLine(raw(invalid)));
  }
});
test('requests use fresh SDK UUIDs and replies preserve absent and explicit null',()=>{
  const first=requestLine('ext.features',undefined),second=requestLine('ext.panes',{text:'日本語'});
  assert(uuid(first.id));assert.notEqual(first.id,second.id);
  assert.deepEqual(parseJSON(first.bytes),{id:first.id,method:'ext.features'});
  for(const result of [undefined,null]){
    const value={type:'ext.result',id:first.id,ok:true};if(result!==undefined)value.result=result;
    const reply=decodeHostLine(raw(value));assert.equal(reply.result,result);
  }
  const reply=decodeHostLine(raw({type:'ext.result',id:first.id,ok:false,error:{code:'unsupported',message:'private-host-message'}}));
  const error=new SdkError('Business',reply.error);assert.equal(error.service.message,'private-host-message');
  assert(!`${error} ${error.stack} ${inspect(error)} ${JSON.stringify(error)}`.includes('private-host-message'));
  for(const params of [null,[],1])rejects(()=>requestLine('ext.panes',params),'InvalidInput');
  rejects(()=>requestLine('😀'.repeat(65),undefined),'InvalidInput');
  assert(uuid(requestLine('😀'.repeat(64),undefined).id));
});
test('current event shapes reject malformed data instead of treating it as a reply',()=>{
  assert.equal(decodeHostLine(Buffer.from('{"type":"ext.dropped","count":18446744073709551615}')).value.count,18446744073709551615n);
  assert.equal(decodeHostLine(raw({type:'custom.event',data:{ok:true}})).type,'custom.event');
  for(const value of [{type:'ext.panes',panes:null},{type:'ext.error',code:1,message:'x'},{type:'ext.dropped',count:0},{type:'ext.result',id:3,ok:true},{type:'display.closed',paneId:'bad',name:'x',reason:'x',at:'x'}])rejects(()=>decodeHostLine(raw(value)));
});
test('framing keeps split Unicode/CRLF bytes, blank rules and poison on partial EOF',()=>{
  const f=new Framer();assert.deepEqual(f.feed(Buffer.from(' \t\r\n"')),[]);
  assert.deepEqual(f.feed(Uint8Array.of(240,159)),[]);
  assert.deepEqual(f.feed(Uint8Array.of(152,128,34,13)),[]);
  const lines=f.feed(Buffer.from('\n{}\n'));assert.equal(parseJSON(lines[0]),'😀');assert.deepEqual(parseJSON(lines[1]),{});
  f.finish();assert.equal(f.feed(Uint8Array.of(11,10))[0][0],11);
  f.feed(Buffer.from('{}'));rejects(()=>f.finish(),'Truncated');assert.equal(f.heldBytes,0);rejects(()=>f.feed(Buffer.from('\n')));
  const invalid=new Framer();rejects(()=>parseJSON(invalid.feed(Uint8Array.of(255,10))[0]));
});
test('framing accepts its exact line limit and releases storage on overrun',()=>{
  const f=new Framer(),body=Buffer.alloc(READ_BYTES,120);
  for(let start=0;start<body.length;start+=CHUNK_BYTES)assert.deepEqual(f.feed(body.subarray(start,start+CHUNK_BYTES)),[]);
  assert.equal(f.feed(Buffer.from('\r\n'))[0].length,READ_BYTES);assert.equal(f.heldBytes,0);
  for(let start=0;start<body.length;start+=CHUNK_BYTES)f.feed(body.subarray(start,start+CHUNK_BYTES));
  rejects(()=>f.feed(Buffer.from('x')),'ObservationLimit');assert.equal(f.heldBytes,0);assert(!inspect(f).includes('xxxx'));
  rejects(()=>new Framer().feed(Buffer.alloc(CHUNK_BYTES+1)),'ObservationLimit');
});
