import {test} from 'node:test';
import assert from 'node:assert/strict';
import {PassThrough,Writable} from 'node:stream';
import {setTimeout as delay} from 'node:timers/promises';
import {connect,SdkError,taskKinds,taskPrepare,taskStart,taskStatus,taskCancel,taskOperatorRequest,taskOperatorStatus,taskOperatorCancel,taskOperatorPrompt,taskOperatorPromptStatus} from '../src/index.mjs';
const id='9909396f-0463-4099-82af-95ac6815ec65',other='9909396f-0463-4099-82af-95ac6815ec66';
const methods=['task.kinds','task.prepare','task.start','task.status','task.cancel'];
const kinds=()=>({kinds:['claude','codex','muse','agy','copilot'].map(kind=>({kind,available:true}))});
const target=()=>({pane_id:id,instance_id:other});
const prepare=()=>({...target(),kind:'codex',task_file:'task.md'});
const ref=()=>({task_id:id});
const ready=()=>({task_id:id,kind:'codex',task_file:'task.md',state:'ready',pane_id:null,run_id:null,error:null,save_effect:'none',cleanup_incomplete:false,cancel_allowed:true});
const hello=(available=methods)=>({type:'ext.hello',v:1,runId:id,extension:{id:'task-sdk',scope:'user'},allow:['agent-start'],onUnresponsive:'pass',methods:['ext.features','ext.panes',...available],events:['ext.hello','ext.result','ext.error','ext.dropped','ext.panes'],display:{features:[],scriptEnabled:false,limits:{}},limits:{lineBytes:4194304,requestsPerSec:50,inputBytesPerSec:2097152,outQueueLines:512,displays:16,displayBytes:8388608}});
const observed=promise=>promise.then(value=>({value}),error=>({error}));
async function host(available=methods){
 const input=new PassThrough(),requests=[],all=[];let waiter;
 const output=new Writable({write(bytes,_encoding,callback){const r=JSON.parse(bytes.toString());all.push(r);if(waiter){const resolve=waiter;waiter=undefined;resolve(r);}else requests.push(r);callback();}});
 const opened=connect(input,output);const send=v=>input.write(Buffer.from(JSON.stringify(v)+'\n'));send(hello(available));const session=await opened;
 const next=()=>requests.length?Promise.resolve(requests.shift()):new Promise(resolve=>{assert.equal(waiter,undefined);waiter=resolve;});
 const reply=(r,result)=>send({type:'ext.result',id:r.id,ok:true,result});
 return {session,next,reply,send,all};
}
const opts={timeout:10000};
test('task helpers use exact five current methods and immutable results',opts,async()=>{
 const h=await host();try{
  let call=taskKinds(h.session,target(),{timeoutMs:1000}),r=await h.next();assert.equal(r.method,'task.kinds');assert.deepEqual(r.params,target());h.reply(r,kinds());const listed=await call;assert.deepEqual(listed,kinds());assert(Object.isFrozen(listed)&&Object.isFrozen(listed.kinds)&&Object.isFrozen(listed.kinds[0]));
  call=taskPrepare(h.session,prepare());r=await h.next();assert.equal(r.method,'task.prepare');assert.deepEqual(r.params,prepare());h.reply(r,ready());assert.deepEqual(await call,ready());
  for(const [method,helper]of [['task.start',taskStart],['task.status',taskStatus],['task.cancel',taskCancel]]){call=helper(h.session,ref());r=await h.next();assert.equal(r.method,method);assert.deepEqual(r.params,ref());const v={...ready(),state:'queued'};h.reply(r,v);const result=await call;assert.deepEqual(result,v);assert(Object.isFrozen(result));}
  assert.equal(h.all.length,5);
 }finally{await h.session.close();}
});
test('prepare uses a bounded snapshot while caller changes its input',opts,async()=>{
 const h=await host();try{const params=prepare(),call=taskPrepare(h.session,params);params.kind='claude';params.task_file='other.md';const r=await h.next();assert.deepEqual(r.params,prepare());h.reply(r,ready());assert.deepEqual(await call,ready());}finally{await h.session.close();}
});
test('invalid task inputs accessors proxies and excessive budgets never reach transport',opts,async()=>{
 const h=await host();try{
  let reads=0;const value=prepare();Object.defineProperty(value,'task_file',{enumerable:true,get(){reads++;return 'task.md';}});
  await assert.rejects(taskPrepare(h.session,value,{timeoutMs:40}),{kind:'InvalidInput'});assert.equal(reads,0);
  let traps=0;await assert.rejects(taskPrepare(h.session,new Proxy(prepare(),{ownKeys(){traps++;return [];}})),{kind:'InvalidInput'});assert.equal(traps,0);
  for(const patch of [{pane_id:'bad'},{instance_id:'00000000-0000-0000-0000-000000000000'},{kind:'shell'},{task_file:'../private'},{task_file:'/absolute'},{task_file:'a//b'},{task_file:'a\\b'},{task_file:'C:file'},{task_file:'a/./b'},{task_file:'a\0b'},{extra:true},{task_file:'x'.repeat(4097)},{task_file:'\u0001'.repeat(3000)}])await assert.rejects(taskPrepare(h.session,{...prepare(),...patch},{timeoutMs:40}),{kind:'InvalidInput'});
  for(const helper of [taskStart,taskStatus,taskCancel])await assert.rejects(helper(h.session,{task_id:id,extra:true}),{kind:'InvalidInput'});
  assert.equal(h.all.length,0);
 }finally{await h.session.close();}
});
test('prepare rejects mismatched selected kind and task file replies',opts,async()=>{
 const h=await host();try{for(const patch of [{kind:'claude'},{task_file:'other.md'}]){const call=observed(taskPrepare(h.session,prepare())),r=await h.next();h.reply(r,{...ready(),...patch});assert.equal((await call).error?.kind,'Protocol');}}finally{await h.session.close();}
});
test('known ID helpers reject a valid status belonging to another task',opts,async()=>{
 const h=await host();try{for(const helper of [taskStart,taskStatus,taskCancel]){const call=observed(helper(h.session,ref())),r=await h.next();h.reply(r,{...ready(),task_id:other});assert.equal((await call).error?.kind,'Protocol');}}finally{await h.session.close();}
});
test('status boundary enforces current nullability states cancel and save effects',opts,async()=>{
 const h=await host();try{
  for(const patch of [{extra:true},{task_id:'bad'},{pane_id:'bad'},{state:'done'},{state:'started'},{cancel_allowed:false},{error:'task_result_unknown'},{save_effect:'unknown'},{task_file:'../private'},{run_id:other},{cleanup_incomplete:true},{error:'other'},{cancel_allowed:0}]){const call=observed(taskStatus(h.session,ref())),r=await h.next();h.reply(r,{...ready(),...patch});assert.equal((await call).error?.kind,'Protocol');}
  const valid=[{state:'failed',error:'task_save_failed',cleanup_incomplete:true},{state:'unknown',error:'task_result_unknown',pane_id:other,save_effect:'unknown'},{state:'cancelled',error:'task_cancelled'},{state:'creating',pane_id:other,save_effect:'unknown'},{state:'started',pane_id:other,run_id:id,save_effect:'replaced'},{state:'committed',pane_id:other,run_id:id,save_effect:'replaced'}];
  for(const patch of valid){const v={...ready(),...patch,cancel_allowed:['preparing','ready','queued','creating'].includes(patch.state)},call=taskStatus(h.session,ref()),r=await h.next();h.reply(r,v);assert.deepEqual(await call,v);}
 }finally{await h.session.close();}
});
test('kinds accepts only the fixed ordered boolean entries',opts,async()=>{
 const h=await host();try{for(let patch=0;patch<4;patch++){const v=kinds();if(patch===0)v.kinds.reverse();if(patch===1)v.kinds[0].available=1;if(patch===2)v.kinds[0].path='private executable';if(patch===3)v.extra=true;const call=observed(taskKinds(h.session,target())),r=await h.next();h.reply(r,v);assert.equal((await call).error?.kind,'Protocol');}}finally{await h.session.close();}
});
test('unadvertised task method is rejected before transport',opts,async()=>{
 const h=await host([]);try{for(const helper of [taskStart,taskStatus,taskCancel])await assert.rejects(helper(h.session,ref(),{timeoutMs:40}),{kind:'Unsupported'});assert.equal(h.all.length,0);}finally{await h.session.close();}
});
test('accepted escaped path fits the larger status envelope',opts,async()=>{
 const h=await host();try{
  let params;for(let n=2600;n<2800;n++){const path=Array.from({length:Math.ceil(n/200)},(_,i)=>'\u0001'.repeat(Math.min(200,n-i*200))).join('/');const v={...prepare(),task_file:path};if(Buffer.byteLength(JSON.stringify(v))>16384)break;params=v;}
  assert(params);const call=taskPrepare(h.session,params),r=await h.next();assert.equal(r.params.task_file,params.task_file);const value={...ready(),task_file:params.task_file};assert(Buffer.byteLength(JSON.stringify(value))>16384);h.reply(r,value);assert.deepEqual(await call,value);
 }finally{await h.session.close();}
});
test('sent timeout and abort remain unknown without automatic start replay',opts,async()=>{
 for(const abort of [false,true]){const h=await host();try{const controller=new AbortController(),call=observed(taskStart(h.session,ref(),{timeoutMs:40,signal:controller.signal})),r=await h.next();if(abort)controller.abort();assert.equal((await call).error?.kind,'OutcomeUnknown');await delay(70);assert.equal(h.all.length,1);assert.equal(r.method,'task.start');h.reply(r,{...ready(),state:'queued'});}finally{await h.session.close();}}
});
test('host business error passes through with redacted diagnostics and no retry',opts,async()=>{
 const h=await host();try{const call=observed(taskStatus(h.session,ref())),r=await h.next();h.send({type:'ext.result',id:r.id,ok:false,error:{code:'task_not_found',message:'PRIVATE_TASK_DETAIL'}});const error=(await call).error;assert(error instanceof SdkError);assert.equal(error.kind,'Business');assert.equal(error.service.code,'task_not_found');assert(!`${error} ${JSON.stringify(error)}`.includes('PRIVATE_TASK_DETAIL'));assert.equal(h.all.length,1);}finally{await h.session.close();}
});

const operatorMethods = ['task.operator_request', 'task.operator_status', 'task.operator_cancel'];
const operatorResult = () => ({...prepare(), request_id:id, workspace_id:other, extension:'task-sdk', state:'pending', failure:null});

test('operator methods check capabilities and correlate the same application and request', opts, async () => {
 const peer = await host(operatorMethods);
 try {
  const started = taskOperatorRequest(peer.session, prepare());
  const request = await peer.next();
  assert.equal(request.method, 'task.operator_request');
  assert.deepEqual(request.params, prepare());
  peer.reply(request, operatorResult());
  assert.deepEqual(await started, operatorResult());
  for (const [method, helper] of [['task.operator_status', taskOperatorStatus], ['task.operator_cancel', taskOperatorCancel]]) {
   const pending = helper(peer.session, {request_id:id});
   const wire = await peer.next();
   assert.equal(wire.method, method);
   assert.deepEqual(wire.params, {request_id:id});
   const state = method === 'task.operator_status' ? 'claimed' : 'cancelled';
   peer.reply(wire, {...operatorResult(), state});
   assert.equal((await pending).state, state);
  }
  const mismatched = observed(taskOperatorRequest(peer.session, prepare()));
  peer.reply(await peer.next(), {...operatorResult(), instance_id:id});
  assert.equal((await mismatched).error?.kind, 'Protocol');
  const unrelated = observed(taskOperatorStatus(peer.session, {request_id:id}));
  peer.reply(await peer.next(), {...operatorResult(), request_id:other});
  assert.equal((await unrelated).error?.kind, 'Protocol');
  for (const patch of [{kind:'agy'}, {task_file:'name\n.md'}, {task_file:'"'.repeat(3000)}, {operator:'elsewhere'}]) {
   await assert.rejects(taskOperatorRequest(peer.session, {...prepare(), ...patch}), {kind:'InvalidInput'});
  }
  assert.equal(peer.all.length, 5);
 } finally {
  await peer.session.close();
 }
});

test('operator status accepts correlated activation outcomes and rejects private fields', opts, async () => {
 const peer = await host(operatorMethods);
 try {
  for (const state of [{state:'launched', failure:null}, {state:'unknown', failure:null},
   {state:'failed', failure:'engine_unavailable'}]) {
   const pending = taskOperatorStatus(peer.session, {request_id:id});
   peer.reply(await peer.next(), {...operatorResult(), ...state});
   assert.deepEqual(await pending, {...operatorResult(), ...state});
  }
  for (const patch of [{state:'unknown', failure:'internal'}, {state:'launched', claim:'private'},
   {state:'launched', location:{pane_id:other}}, {state:'failed', failure:'arbitrary failure'}]) {
   const pending = observed(taskOperatorStatus(peer.session, {request_id:id}));
   peer.reply(await peer.next(), {...operatorResult(), ...patch});
   assert.equal((await pending).error?.kind, 'Protocol');
  }
 } finally {
  await peer.session.close();
 }
});

test('additional instruction helpers preserve app target and correlate the receipt', opts, async () => {
 const createMethod = 'task.operator_prompt', statusMethod = 'task.operator_prompt_status';
 const peer = await host([createMethod, statusMethod]);
 try {
  const params = {...target(), request_id:id, task_file:'more.md'};
  const reference = {...target(), request_id:id, instruction_id:other};
  const receipt = {request_id:id, instruction_id:other, task_file:'more.md', state:'queued'};
  for (const [helper, method, input] of [
   [taskOperatorPrompt, createMethod, params],
   [taskOperatorPromptStatus, statusMethod, reference],
  ]) {
   const pending = helper(peer.session, input);
   const wire = await peer.next();
   assert.equal(wire.method, method);
   assert.deepEqual(wire.params, input);
   peer.reply(wire, receipt);
   const result = await pending;
   assert.deepEqual(result, receipt);
   assert(Object.isFrozen(result));
  }
  const delivering = taskOperatorPromptStatus(peer.session, reference);
  peer.reply(await peer.next(), {...receipt, state:'delivering'});
  assert.equal((await delivering).state, 'delivering');
  for (const state of ['sent', 'failed', 'unknown']) {
   const completed = taskOperatorPromptStatus(peer.session, reference);
   peer.reply(await peer.next(), {...receipt, state});
   assert.equal((await completed).state, state);
  }
  for (const patch of [{instruction_id:id}, {state:'worked'}, {body:'private'}]) {
   const pending = observed(taskOperatorPromptStatus(peer.session, reference));
   peer.reply(await peer.next(), {...receipt, ...patch});
   assert.equal((await pending).error?.kind, 'Protocol');
  }
  for (const patch of [{task_file:'../private'}, {task_file:'break\n.md'}, {claim:'private'}]) {
   await assert.rejects(taskOperatorPrompt(peer.session, {...params, ...patch}), {kind:'InvalidInput'});
  }
  assert.equal(peer.all.length, 9);
 } finally {
  await peer.session.close();
 }
});
