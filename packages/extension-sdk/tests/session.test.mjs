import test from 'node:test';
import assert from 'node:assert/strict';
import { Duplex, PassThrough, Readable, Writable } from 'node:stream';
import { getEventListeners, once } from 'node:events';
import { setImmediate as turn, setTimeout as delay } from 'node:timers/promises';
import { inspect } from 'node:util';
import { connect, SdkError } from '../src/index.mjs';

const options={timeout:10000};
const observed=promise=>promise.then(value=>({value}),error=>({error}));
const kind=expected=>error=>error instanceof SdkError&&error.kind===expected;
const hello=()=>({type:'ext.hello',v:1,runId:'9909396f-0463-4099-82af-95ac6815ec65',extension:{id:'test',scope:'user'},allow:[],onUnresponsive:'pass',methods:['ext.features','ext.panes'],events:['ext.hello','ext.result','ext.error','ext.dropped','ext.panes'],display:{features:[],scriptEnabled:false,limits:{}},limits:{lineBytes:4194304,requestsPerSec:50,inputBytesPerSec:2097152,outQueueLines:512,displays:16,displayBytes:8388608}});
function host({hold=false}={}){
  const input=new PassThrough(),requests=[];let waiter;
  const output=new Writable({highWaterMark:1,write(bytes,_encoding,callback){
    const item={request:JSON.parse(bytes.toString()),callback};
    if(waiter){const resolve=waiter;waiter=undefined;resolve(item);}else requests.push(item);
    if(!hold)callback();
  }});
  const next=()=>requests.length?Promise.resolve(requests.shift()):new Promise(resolve=>{assert.equal(waiter,undefined);waiter=resolve;});
  const send=value=>input.write(Buffer.from(JSON.stringify(value)+'\n'));
  const reply=(request,result=undefined)=>{const message={type:'ext.result',id:request.id,ok:true};if(result!==undefined)message.result=result;send(message);};
  const open=async(timeout=500)=>{const ready=connect(input,output,{helloTimeoutMs:timeout});send(hello());return ready;};
  return {input,output,requests,next,send,reply,open};
}
async function barrier(session,h){h.send({type:'ext.error',code:'barrier',message:'private'});assert.equal((await session.nextEvent()).value.code,'barrier');}

test('a small hello arrives without filling 8192 bytes or ending the stream',options,async()=>{
  const h=host();const session=await h.open(500);
  assert.equal(h.input.readableEnded,false);assert.equal(session.hello.extension.id,'test');
  const report=await session.close();assert.equal(report.mode,'streams-closed');assert.equal(report.unresolved,0);
  assert(h.input.closed&&h.output.closed);
});
test('concurrent calls correlate reverse replies and distinguish absent, null and business errors',options,async()=>{
  const h=host(),session=await h.open();
  const a=session.call('ext.features'),b=session.call('ext.panes',{});
  const first=(await h.next()).request,second=(await h.next()).request;
  assert.notEqual(first.id,second.id);h.reply(second,null);h.reply(first);
  assert.equal(await a,undefined);assert.equal(await b,null);
  const error=observed(session.call('ext.approve'));
  const request=(await h.next()).request;
  h.send({type:'ext.result',id:request.id,ok:false,error:{code:'unsupported',message:'private-host-message'}});
  const result=(await error).error;assert.equal(result.kind,'Business');assert.equal(result.service.code,'unsupported');
  assert(!`${result} ${result.stack} ${inspect(result)} ${JSON.stringify(result)}`.includes('private-host-message'));
  await session.close();
});
test('queued Abort resists stopImmediatePropagation and removes only its own listener',options,async()=>{
  const h=host(),session=await h.open(),controller=new AbortController();
  controller.signal.addEventListener('abort',event=>event.stopImmediatePropagation());
  const baseline=getEventListeners(controller.signal,'abort').length;
  const result=observed(session.call('ext.features',undefined,{signal:controller.signal}));
  assert.equal(getEventListeners(controller.signal,'abort').length,baseline+1);
  controller.abort(Error('private-abort-reason'));
  const error=(await result).error;assert.equal(error.kind,'CancelledBeforeSend');
  assert(!`${error} ${error.stack} ${inspect(error)}`.includes('private-abort-reason'));
  assert.equal(getEventListeners(controller.signal,'abort').length,baseline);
  await turn();assert.equal(h.requests.length,0);await session.close();
});
test('an admission exception settles the original promise without an orphan rejection or write',options,async()=>{
  const h=host(),session=await h.open(),controller=new AbortController();
  controller.signal.addEventListener=()=>{throw Error('private-subscription-error');};
  await assert.rejects(session.call('ext.features',undefined,{signal:controller.signal}),kind('InvalidInput'));
  await turn();assert.equal(h.requests.length,0);assert(!inspect(session).includes('private-subscription-error'));
  await session.close();
});
test('sent Abort keeps eight tombstones, and a late reply frees only its own slot',options,async()=>{
  const h=host(),session=await h.open(),requests=[];
  for(let i=0;i<8;i++){
    const controller=new AbortController();const result=observed(session.call('ext.features',undefined,{signal:controller.signal}));
    requests.push((await h.next()).request);controller.abort();assert.equal((await result).error.kind,'OutcomeUnknown');
    assert.equal(getEventListeners(controller.signal,'abort').length,0);
  }
  await assert.rejects(session.call('ext.panes'),kind('Busy'));
  h.reply(requests[0],'old');await barrier(session,h);
  const pending=session.call('ext.panes');const fresh=(await h.next()).request;
  assert(!requests.some(request=>request.id===fresh.id));h.reply(fresh,'new');assert.equal(await pending,'new');
  const report=await session.close();assert.equal(report.unresolved,7);
});
test('a blocked write leaves read and deadlines live and never emits expired or cancelled queued lines',options,async()=>{
  const h=host({hold:true}),session=await h.open();
  const first=observed(session.call('block',undefined,{timeoutMs:100}));const active=await h.next();
  await barrier(session,h);
  const second=observed(session.call('queued-timeout',undefined,{timeoutMs:15}));
  assert.equal((await second).error.kind,'TimedOutBeforeSend');assert.equal((await first).error.kind,'OutcomeUnknown');
  const controller=new AbortController();const third=observed(session.call('queued-cancel',undefined,{signal:controller.signal}));controller.abort();
  assert.equal((await third).error.kind,'CancelledBeforeSend');
  active.callback();await turn();
  const after=session.call('after');const next=await h.next();assert.equal(next.request.method,'after');
  next.callback();h.reply(next.request,42);assert.equal(await after,42);
  h.reply(active.request);await barrier(session,h);
  assert.equal(h.requests.length,0);await session.close();
});
test('outgoing bytes include the blocked active writer while admission slots remain available',options,async()=>{
  const h=host({hold:true}),session=await h.open(),params={text:'x'.repeat(3*1024*1024)};
  const first=observed(session.call('large',params));const active=await h.next();
  const second=observed(session.call('large',params));
  await assert.rejects(session.call('large',params),kind('Busy'));
  const closing=session.close();active.callback();await closing;
  assert.equal((await first).error.kind,'OutcomeUnknown');assert.equal((await second).error.kind,'ClosedBeforeSend');
});
test('a result arriving before the write callback never releases active bytes or replays the request',options,async()=>{
  const h=host({hold:true}),session=await h.open(),params={text:'x'.repeat(3*1024*1024)};
  const first=session.call('early',params);const active=await h.next();h.reply(active.request,'accepted');assert.equal(await first,'accepted');
  const second=observed(session.call('queued',params));await assert.rejects(session.call('too-large',params),kind('Busy'));
  assert.equal(h.requests.length,0);active.callback();const next=await h.next();assert.equal(next.request.method,'queued');
  next.callback();h.reply(next.request,'done');assert.equal((await second).value,'done');await session.close();
});
test('normal EOF drains coalesced pane events then wakes an empty pending consumer',options,async()=>{
  const h=host(),session=await h.open();for(let i=0;i<100;i++)h.send({type:'ext.panes',panes:[i]});
  h.input.end();const report=await session.closed();assert.equal(report.reason,'Eof');
  assert.deepEqual((await session.nextEvent()).value.panes,[99]);assert.equal(await session.nextEvent(),undefined);
  const other=host(),next=await other.open();const wait=next.nextEvent();
  await assert.rejects(next.nextEvent(),kind('Busy'));other.input.end();assert.equal(await wait,undefined);await next.closed();
});
test('required event overflow preserves existing data and returns the terminal fault once',options,async()=>{
  const h=host(),session=await h.open();for(let i=0;i<33;i++)h.send({type:'ext.error',code:'diagnostic',message:String(i)});
  assert.equal((await session.closed()).reason,'ObservationLimit');
  for(let i=0;i<32;i++)assert.equal((await session.nextEvent()).value.message,String(i));
  await assert.rejects(session.nextEvent(),kind('ObservationLimit'));assert.equal(await session.nextEvent(),undefined);
});
test('large pane replacement does not deadlock and required event byte overflow is explicit',options,async()=>{
  const h=host(),session=await h.open();
  for(let i=0;i<2;i++){
    if(!h.send({type:'ext.panes',panes:[i,'x'.repeat(5*1024*1024)]}))await once(h.input,'drain');
    const pending=session.call('ext.features');const {request}=await h.next();h.reply(request);await pending;
  }
  assert.equal((await session.nextEvent()).value.panes[0],1);
  if(!h.send({type:'ext.error',code:'large',message:'x'.repeat(5*1024*1024)}))await once(h.input,'drain');
  h.send({type:'ext.error',code:'large',message:'x'.repeat(4*1024*1024)});
  assert.equal((await session.closed()).reason,'ObservationLimit');assert.equal((await session.nextEvent()).type,'ext.error');
  await assert.rejects(session.nextEvent(),kind('ObservationLimit'));
});
test('unknown and duplicate reply IDs are terminal and never complete another request',options,async()=>{
  for(const duplicate of [false,true]){
    const h=host(),session=await h.open();const result=observed(session.call('ext.features'));const {request}=await h.next();
    if(duplicate){h.reply(request);await result;}
    h.send({type:'ext.result',id:duplicate?request.id:'2a91c3e8-012c-4455-971d-f5102e7469f8',ok:true});
    assert.equal((await session.closed()).reason,'Protocol');
    if(!duplicate)assert.equal((await result).error.kind,'OutcomeUnknown');
    await assert.rejects(session.nextEvent(),kind('Protocol'));assert.equal(await session.nextEvent(),undefined);
  }
});
test('truncated input, unexpected hello and nonadvertised events do not recover silently',options,async()=>{
  for(const payload of ['{}',JSON.stringify(hello())+'\n',JSON.stringify({type:'not.advertised'})+'\n']){
    const h=host(),session=await h.open();h.input.end(payload);
    assert.equal((await session.closed()).reason,payload==='{}'?'Truncated':'Protocol');
    await assert.rejects(session.nextEvent(),kind(payload==='{}'?'Truncated':'Protocol'));
  }
});
test('failed constructor closes owned streams and cleanup removes only SDK listeners',options,async()=>{
  const h=host();await assert.rejects(connect(h.input,h.output,{helloTimeoutMs:10}),kind('TimedOutBeforeSend'));
  await turn();assert(h.input.closed&&h.output.closed);
  const other=host();const external=()=>{};other.input.on('error',external);
  const session=await other.open();await session.close();
  assert.deepEqual(other.input.listeners('error'),[external]);
  assert.equal(other.input.listenerCount('readable'),0);assert.equal(other.input.listenerCount('end'),0);
  assert.equal(other.output.listenerCount('drain'),0);assert.equal(other.output.listenerCount('error'),0);
  await assert.rejects(session.call('ext.panes'),kind('ClosedBeforeSend'));
});
test('shutdown observation timeout retains an unfinished write owner until its actual callback',options,async()=>{
  const h=host({hold:true}),session=await h.open();const pending=observed(session.call('held'));const active=await h.next();
  const first=session.close();assert.equal(session.close(),first);
  await assert.rejects(first,kind('ShutdownIncomplete'));assert.equal((await pending).error.kind,'OutcomeUnknown');
  let closed=false;session.closed().then(()=>{closed=true;});await delay(10);assert.equal(closed,false);
  active.callback();const report=await session.closed();assert.equal(report.unresolved,1);assert.equal(report.mode,'streams-closed');
  await assert.rejects(session.close(),kind('ShutdownIncomplete'));
});

test('ordinary stream IO errors become fixed Transport diagnostics and resolve outstanding calls as unknown',options,async()=>{
  const h=host(),session=await h.open();const pending=observed(session.call('ext.features'));await h.next();
  h.input.destroy(Error('private-read-transport'));
  assert.equal((await pending).error.kind,'OutcomeUnknown');assert.equal((await session.closed()).reason,'Transport');
  const terminal=await observed(session.nextEvent());assert.equal(terminal.error.kind,'Transport');
  assert(!`${terminal.error} ${terminal.error.stack} ${inspect(session)}`.includes('private-read-transport'));
  const input=new PassThrough(),output=new Writable({write(_bytes,_encoding,callback){callback(Error('private-write-transport'));}});
  const ready=connect(input,output);input.write(JSON.stringify(hello())+'\n');const other=await ready;
  await assert.rejects(other.call('ext.features'),kind('OutcomeUnknown'));
  assert.equal((await other.closed()).reason,'Transport');await assert.rejects(other.nextEvent(),kind('Transport'));
});
test('one owned Duplex closes once and repeated completed calls release Abort subscriptions',options,async()=>{
  const requests=[];let destroys=0;
  const stream=new Duplex({read(){},write(bytes,_encoding,callback){requests.push(JSON.parse(bytes));callback();},destroy(error,callback){destroys++;callback(error);}});
  const ready=connect(stream,stream);stream.push(JSON.stringify(hello())+'\n');const session=await ready,controller=new AbortController();
  for(let i=0;i<16;i++){
    const pending=session.call('ext.features',undefined,{signal:controller.signal});await turn();
    const request=requests.shift();assert(request);
    stream.push(JSON.stringify({type:'ext.result',id:request.id,ok:true})+'\n');await pending;
    assert.equal(getEventListeners(controller.signal,'abort').length,0);
  }
  const first=session.close();assert.equal(session.close(),first);
  const report=await first;assert.equal(report.unresolved,0);assert.equal(destroys,1);assert(stream.closed);
});
test('invalid transport mode or options reject before taking ownership',options,async()=>{
  const h=host();h.input.setEncoding('utf8');
  await assert.rejects(connect(h.input,h.output),kind('InvalidInput'));assert(!h.input.destroyed&&!h.output.destroyed);
  h.input.destroy();h.output.destroy();
  const other=host();await assert.rejects(connect(other.input,other.output,{unknown:true}),kind('InvalidInput'));
  assert(!other.input.destroyed&&!other.output.destroyed);other.input.destroy();other.output.destroy();
});

test('a buffer produced synchronously by read(0) cannot exceed the observed input cap or publish hello first',options,async()=>{
  const bytes=Buffer.alloc(8*1024*1024+8192+1,10);bytes.write(JSON.stringify(hello())+'\n');
  let pushed=false;
  const input=new Readable({read(){if(!pushed){pushed=true;this.push(bytes);}}});
  const output=new Writable({write(_chunk,_encoding,callback){callback();}});
  await assert.rejects(connect(input,output),kind('ObservationLimit'));
  await turn();assert(input.closed&&output.closed);
});

test('a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap',options,async()=>{
  const h=host(),session=await h.open(),original=h.input.read;
  const bytes=Buffer.alloc(8*1024*1024+8192+1,10);bytes.write(JSON.stringify({type:'ext.error',code:'must-not-dispatch',message:'fixture'})+'\n');
  let injected=false;
  h.input.read=function(size){if(size===0&&!injected){injected=true;this.push(bytes);}return original.call(this,size);};
  try{
    const waiting=session.nextEvent();h.input.emit('readable');
    await assert.rejects(waiting,kind('ObservationLimit'));
    assert.equal((await session.closed()).reason,'ObservationLimit');
  }finally{h.input.read=original;await session.close();}
});
