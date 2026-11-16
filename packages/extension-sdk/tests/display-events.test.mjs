import test from 'node:test';
import assert from 'node:assert/strict';
import {decodeHostLine} from '../src/wire.mjs';
import {SdkError} from '../src/index.mjs';
const P='11111111-1111-4111-8111-111111111111',I='22222222-2222-4222-8222-222222222222',V='33333333-3333-4333-8333-333333333333',O='44444444-4444-4444-8444-444444444444';
const closed=()=>({type:'display.closed',paneId:P,displayId:I,version:V,name:'status',reason:'dismissed',at:'2026-11-17T00:00:00.000Z'});
const action=()=>({type:'display.action',paneId:P,displayId:I,version:V,operationId:O,name:'status',action:'save',at:'2026-11-17T00:00:00.000Z'});
const accepted=value=>assert.deepEqual(decodeHostLine(Buffer.from(JSON.stringify(value))).value,value);
const denied=value=>assert.throws(()=>decodeHostLine(Buffer.from(JSON.stringify(value))),error=>error instanceof SdkError&&error.kind==='Protocol');
test('current closed preserves targets and accepts only native reasons',()=>{
 for(const reason of ['closed','dismissed','ttl','pane_closed','out_of_scope','run_stopped','script_disabled','render_failed','navigated','unresponsive','focus_steal'])accepted({...closed(),reason});denied({...closed(),reason:'user'});
});
test('current action preserves target operation and optional string data',()=>{accepted(action());accepted({...action(),data:JSON.parse('{"title":"日本語\\n","__proto__":"literal"}')});});
test('missing legacy alias unknown fields and bad target IDs fail',()=>{
 for(const base of [closed(),action()]){
  for(const key of ['paneId','displayId','version','name','at']){const value={...base};delete value[key];denied(value);}
  for(const key of ['paneId','displayId','version'])denied({...base,[key]:'00000000-0000-0000-0000-000000000000'});
  if(base.type==='display.action')denied({...base,operationId:'00000000-0000-0000-0000-000000000000'});
  denied({...base,content:'private payload'});
 }
 const old=closed();delete old.displayId;delete old.version;denied(old);const value=action();delete value.operationId;denied(value);denied({...value,operation_id:O});
});
test('display names actions times and string data have current bounds',()=>{
 for(const base of [closed(),action()])for(const [key,value]of [['name',''],['name','日本語'],['name','x'.repeat(33)],['at',''],['at','x'.repeat(41)],['at','now\u0085']])denied({...base,[key]:value});
 const base={...action(),name:'x'.repeat(32),action:'x'.repeat(64),at:'x'.repeat(40)};accepted(base);
 for(const value of ['', 'x/y','x'.repeat(65)])denied({...base,action:value});
 for(const data of [null,{x:1},{'':'x'},{['界'.repeat(65)]:'x'},{k:'x'.repeat(8185)},{k:'x'.repeat(4194305)}])denied({...base,data});
 accepted({...base,data:{k:'x'.repeat(8184)}});accepted({...base,data:{['界'.repeat(64)]:'x'}});
 const data=Object.fromEntries(Array.from({length:64},(_,i)=>['k'+i,'']));accepted({...base,data});denied({...base,data:{...data,extra:''}});
});
