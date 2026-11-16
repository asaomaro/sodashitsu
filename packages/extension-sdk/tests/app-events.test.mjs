import test from 'node:test';
import assert from 'node:assert/strict';
import {decodeHostLine} from '../src/wire.mjs';
import {encodeJSON} from '../src/json.mjs';
import {appCall,SdkError} from '../src/index.mjs';
const ID='11111111-1111-4111-8111-111111111111';
const value=()=>({type:'app.call',call_id:ID,operation:'increment',params:{amount:18446744073709551615n},target:{workspace_id:ID,tab_id:ID,pane_id:ID,instance_id:ID,run_id:ID,registration_version:ID,extension_key:'user:private-key'}});
const decode=v=>decodeHostLine(encodeJSON(v));
const denied=v=>assert.throws(()=>decode(v),error=>error instanceof SdkError&&['Protocol','ObservationLimit'].includes(error.kind));
test('app call preserves typed immutable target and exact u64 without changing caller data',()=>{
 const event=decode(value());
 const call=appCall(event);
 assert.deepEqual(call,value());
 assert.equal(call.params.amount,18446744073709551615n);
 assert.ok(Object.isFrozen(call)&&Object.isFrozen(call.target)&&Object.isFrozen(call.params));
 assert.throws(()=>{call.params.amount=0;});
 assert.equal(event.value.params.amount,18446744073709551615n);
 assert.equal(appCall({type:'ext.panes',value:{type:'ext.panes',panes:[]}}),undefined);
});
test('app call rejects missing unknown alias duplicate and noncanonical identity',()=>{
 for(const key of ['type','call_id','operation','params','target']){const v=value();delete v[key];denied(v);}
 for(const key of Object.keys(value().target)){
  const v=value();delete v.target[key];denied(v);
  for(const id of ['', '00000000-0000-0000-0000-000000000000','ABCDEFAB-1111-4111-8111-111111111111']){
   if(key==='extension_key'&&id)continue;const v=value();v.target[key]=id;denied(v);
  }
 }
 for(const key of ['owner','callId','at']){const v=value();v[key]=ID;denied(v);}
 const v=value();v.target.owner='forged';denied(v);
 const raw=encodeJSON(value()).toString().replace('"operation":"increment"','"operation":"increment","operation":"echo"');
 assert.throws(()=>decodeHostLine(Buffer.from(raw)),SdkError);
});
test('app call enforces byte depth node key and object bounds',()=>{
 for(const params of [null,[],0,'x',{x:'x'.repeat(65529)},{x:Array(4096).fill(0)}]){const v=value();v.params=params;denied(v);}
 let nested=0;for(let i=0;i<8;i++)nested={x:nested};const v=value();v.params=nested;denied(v);
 for(const operation of ['', 'x/y','x'.repeat(65)]){const v=value();v.operation=operation;denied(v);}
 for(const key of ['x'.repeat(2049),'x\n','x\u0085']){const v=value();v.target.extension_key=key;denied(v);}
 const maximum=value();maximum.params={x:'x'.repeat(65528)};assert.ok(appCall(decode(maximum)));
 maximum.target.extension_key='界'.repeat(682);assert.ok(appCall(decode(maximum)));
 maximum.target.extension_key+='界';denied(maximum);
});
test('public accessor never executes getters or proxy traps and validates current values again',()=>{
 let ran=false;
 const event={type:'app.call',value:value()};Object.defineProperty(event.value,'params',{enumerable:true,get(){ran=true;return {};}});
 assert.throws(()=>appCall(event),SdkError);assert.equal(ran,false);
 const proxy=new Proxy({}, {get(){ran=true;throw Error();}});
 assert.throws(()=>appCall(proxy),SdkError);assert.equal(ran,false);
 const v=value();v.target.owner='forged';assert.throws(()=>appCall({type:'app.call',value:v}),SdkError);
});
test('current host escaped strings and short float notation retain their original bounded wire sizes',()=>{
 // Rust serde_json host emits short escapes and compact exponent notation.
 const base=value();base.params={text:'\n'.repeat(11000)};
 const wire=JSON.stringify({...base,params:base.params,target:base.target},(_key,v)=>typeof v==='bigint'?v.toString():v);
 assert.ok(Buffer.byteLength(wire)<64*1024);
 const padded=Buffer.alloc(70*1024,32);Buffer.from(wire).copy(padded);assert.ok(appCall(decodeHostLine(padded)));
 assert.throws(()=>decodeHostLine(Buffer.concat([padded,Buffer.from(' ')])),SdkError);
 const event=decodeHostLine(Buffer.from(wire));const call=appCall(event);
 assert.equal(call.params.text.length,11000);
 const numbers=Array(3000).fill('1e-6').join(',');
 const compact=wire.replace(JSON.stringify(base.params),`{"numbers":[${numbers}],"text":"${'x'.repeat(46000)}"}`);
 assert.ok(Buffer.byteLength(compact)<64*1024);
 const floats=appCall(decodeHostLine(Buffer.from(compact)));
 assert.equal(floats.params.numbers.length,3000);assert.equal(floats.params.numbers[0],0.000001);
});
