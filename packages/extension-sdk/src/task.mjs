// Current task contract. Values never confer host Authority; every RPC sends once.
import { encodeJSON, parseJSON } from './json.mjs';
import { fail } from './error.mjs';
const kinds=['claude','codex','muse','agy','copilot'];
const states=['preparing','ready','queued','creating','committed','started','failed','cancelled','unknown'];
const errors=['task_file_invalid','task_changed','task_unavailable','task_stale','task_cancelled','task_busy','task_save_failed','task_spawn_failed','task_internal','task_result_unknown'];
const cancellable=state=>['preparing','ready','queued','creating'].includes(state);
const object=v=>v!==null&&typeof v==='object'&&!Array.isArray(v);
const uuid=v=>typeof v==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(v)&&v!=='00000000-0000-0000-0000-000000000000';
function keys(v,names){if(!object(v)||Object.keys(v).length!==names.length||names.some(n=>!Object.hasOwn(v,n)))fail();}
function bounded(value,maximum){
 const clone=parseJSON(encodeJSON(value,maximum));let nodes=0;
 function visit(v,depth){if(++nodes>128||depth>4)fail();if(object(v)||Array.isArray(v))for(const child of Object.values(v))visit(child,depth+1);}
 visit(clone,1);return clone;
}
function input(value,validate,maximum=16384){try{const v=bounded(value,maximum);validate(v);return Object.freeze(v);}catch{fail('InvalidInput');}}
function path(v){
 if(typeof v!=='string'||!v.length||Buffer.byteLength(v)>4096||/[\0\\:]/.test(v))fail();
 const parts=v.split('/');if(parts.length>64||parts.some(p=>!p||p==='.'||p==='..'))fail();
}
function target(v){if(!uuid(v.pane_id)||!uuid(v.instance_id))fail();}
function ref(v){keys(v,['task_id']);if(!uuid(v.task_id))fail();}
function status(value){
 const v=bounded(value,32768);
 keys(v,['task_id','kind','task_file','state','pane_id','run_id','error','save_effect','cleanup_incomplete','cancel_allowed']);
 if(!uuid(v.task_id)||!kinds.includes(v.kind)||!states.includes(v.state)||v.error!==null&&!errors.includes(v.error))fail();
 path(v.task_file);
 if(v.pane_id!==null&&!uuid(v.pane_id)||v.run_id!==null&&!uuid(v.run_id)||!['none','replaced','unknown'].includes(v.save_effect)||typeof v.cleanup_incomplete!=='boolean'||v.cancel_allowed!==cancellable(v.state))fail();
 if(v.run_id!==null&&v.pane_id===null||v.save_effect!=='none'&&v.pane_id===null)fail();
 if(['preparing','ready','queued'].includes(v.state)&&(v.pane_id!==null||v.run_id!==null||v.error!==null||v.save_effect!=='none'||v.cleanup_incomplete))fail();
 if(v.state==='creating'&&(v.run_id!==null||v.error!==null))fail();
 if(['committed','started'].includes(v.state)&&(v.pane_id===null||v.run_id===null||v.error!==null||v.save_effect!=='replaced'||v.cleanup_incomplete))fail();
 if(v.state==='failed'&&v.error===null||v.state==='cancelled'&&(v.error!=='task_cancelled'||v.run_id!==null)||v.state==='unknown'&&v.error!=='task_result_unknown')fail();
 return Object.freeze(v);
}
async function rpc(session,method,params,options){
 if(!session.hello.methods.includes(method))fail('Unsupported');
 // Transport/Business/OutcomeUnknown pass through without retry or conversion.
 return await session.call(method,params,options);
}
function reply(value,parse){try{return parse(value);}catch{fail('Protocol');}}
/** Fixed interactive kinds. Availability is executable metadata, not model readiness. */
export async function taskKinds(session,params,options){
 const v=input(params,v=>{keys(v,['pane_id','instance_id']);target(v);});
 return reply(await rpc(session,'task.kinds',v,options),value=>{
  const result=bounded(value,16384);keys(result,['kinds']);
  if(!Array.isArray(result.kinds)||result.kinds.length!==5)fail();
  result.kinds.forEach((entry,i)=>{keys(entry,['kind','available']);if(entry.kind!==kinds[i]||typeof entry.available!=='boolean')fail();Object.freeze(entry);});
  Object.freeze(result.kinds);return Object.freeze(result);
 });
}
/** Snapshots a checked relative instruction file, without starting a process. */
export async function taskPrepare(session,params,options){
 const v=input(params,v=>{keys(v,['pane_id','instance_id','kind','task_file']);target(v);if(!kinds.includes(v.kind))fail();path(v.task_file);});
 const result=reply(await rpc(session,'task.prepare',v,options),status);
 if(result.kind!==v.kind||result.task_file!==v.task_file)fail('Protocol');
 return result;
}
async function known(session,method,params,options){
 const v=input(params,ref);
 const result=reply(await rpc(session,method,v,options),status);
 if(result.task_id!==v.task_id)fail('Protocol');
 return result;
}
/** Starts a known prepared ID once. `started` acknowledges OS spawn only. */
export async function taskStart(session,params,options){return known(session,'task.start',params,options);}
/** Explicit lookup only; a missing/expired ID never causes another preparation. */
export async function taskStatus(session,params,options){return known(session,'task.status',params,options);}
/** Cancel intent before commit. Never deletes or kills a generated pane. */
export async function taskCancel(session,params,options){return known(session,'task.cancel',params,options);}

const operatorFields = ['pane_id', 'instance_id', 'kind', 'task_file'];
const operatorStates = ['preparing', 'pending', 'claimed', 'launched', 'unknown', 'cancelled', 'rejected'];
const operatorFailures = ['target_changed', 'invalid_file', 'timeout', 'unavailable',
 'engine_unavailable', 'project_changed', 'cancelled', 'save_failed', 'spawn_failed', 'capacity', 'internal'];

function operatorTarget(value) {
 target(value);
 if (!['claude', 'codex'].includes(value.kind)) fail();
 operatorPath(value.task_file);
}

function operatorPath(file) {
 path(file);
 if (/\p{Cc}/u.test(file)) fail();
}

function operatorSummary(value) {
 const summary = bounded(value, 32768);
 keys(summary, [...operatorFields, 'request_id', 'workspace_id', 'extension', 'state', 'failure']);
 operatorTarget(summary);
 if (!uuid(summary.request_id) || !uuid(summary.workspace_id) ||
     typeof summary.extension !== 'string' || !summary.extension || Buffer.byteLength(summary.extension) > 256 ||
     /\p{Cc}/u.test(summary.extension)) fail();
 if (summary.state === 'failed' ? !operatorFailures.includes(summary.failure)
   : !operatorStates.includes(summary.state) || summary.failure !== null) fail();
 bounded(Object.fromEntries(operatorFields.map(field => [field, summary[field]])), 5120);
 return Object.freeze(summary);
}

/** Ask for operator approval of these instructions. The host starts no agent. */
export async function taskOperatorRequest(session, params, options) {
 const request = input(params, value => { keys(value, operatorFields); operatorTarget(value); }, 5120);
 const summary = reply(await rpc(session, 'task.operator_request', request, options), operatorSummary);
 if (operatorFields.some(field => summary[field] !== request[field])) fail('Protocol');
 return summary;
}

async function operatorKnown(session, method, params, options) {
 const request = input(params, value => {
  keys(value, ['request_id']);
  if (!uuid(value.request_id)) fail();
 }, 5120);
 const summary = reply(await rpc(session, method, request, options), operatorSummary);
 if (summary.request_id !== request.request_id) fail('Protocol');
 return summary;
}

export async function taskOperatorStatus(session, params, options) {
 return operatorKnown(session, 'task.operator_status', params, options);
}

export async function taskOperatorCancel(session, params, options) {
 return operatorKnown(session, 'task.operator_cancel', params, options);
}

function promptTarget(value, extra) {
 keys(value, ['pane_id', 'instance_id', 'request_id', extra]);
 target(value);
 if (!uuid(value.request_id)) fail();
}

function promptReceipt(value) {
 const receipt = bounded(value, 32768);
 keys(receipt, ['request_id', 'instruction_id', 'task_file', 'state']);
 if (!uuid(receipt.request_id) || !uuid(receipt.instruction_id) || !['queued', 'delivering', 'sent', 'failed', 'unknown'].includes(receipt.state)) fail();
 operatorPath(receipt.task_file);
 return Object.freeze(receipt);
}

/** Queue a checked project file for this app's operator task. */
export async function taskOperatorPrompt(session, params, options) {
 const request = input(params, value => {
  promptTarget(value, 'task_file');
  operatorPath(value.task_file);
 }, 5120);
 const receipt = reply(await rpc(session, 'task.operator_prompt', request, options), promptReceipt);
 if (receipt.request_id !== request.request_id || receipt.task_file !== request.task_file) fail('Protocol');
 return receipt;
}

/** Read a known instruction receipt without queueing another instruction. */
export async function taskOperatorPromptStatus(session, params, options) {
 const request = input(params, value => {
  promptTarget(value, 'instruction_id');
  if (!uuid(value.instruction_id)) fail();
 }, 5120);
 const receipt = reply(await rpc(session, 'task.operator_prompt_status', request, options), promptReceipt);
 if (receipt.request_id !== request.request_id || receipt.instruction_id !== request.instruction_id) fail('Protocol');
 return receipt;
}
