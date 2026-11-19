import { connect, stdio, SdkError, type Session, type JsonObject, type CloseReport } from '@sodashitsu/extension-sdk';
import { PassThrough } from 'node:stream';
async function author(session:Session) {
  const params:JsonObject={large:18446744073709551615n,items:[null,true,'text',-0]};
  await session.call('ext.features',params,{signal:new AbortController().signal,timeoutMs:100});
  const report:CloseReport=await session.close();
  const mode:'streams-closed'|'stdio-released'=report.mode;
  if(report.unresolved!==null)report.unresolved.toFixed();
  const event=await session.nextEvent();if(event)event.value;
  return mode;
}
void author;void SdkError;void stdio;void connect(new PassThrough(),new PassThrough());
// @ts-expect-error params must be an object, rather than a positional array.
void stdio().then(session=>session.call('ext.features',[]));
import {appCall,type AppCall,type CallTarget,type JsonValue} from '@sodashitsu/extension-sdk';
async function typedApp(session:Session){
 const event=await session.nextEvent();if(!event)return;
 const call:AppCall|undefined=appCall(event);if(!call)return;
 const target:CallTarget=call.target;target.run_id.toUpperCase();
 const amount:JsonValue|undefined=call.params.amount;void amount;
 // @ts-expect-error current target values are readonly.
 target.run_id='forged';
 // @ts-expect-error params is an object, never an array.
 const invalid:AppCall={type:'app.call',call_id:'x',operation:'echo',params:[],target};void invalid;
}
void typedApp;
import {artifactStamp,artifactOpen,artifactClose,type ArtifactReference} from '@sodashitsu/extension-sdk';
import {statSync} from 'node:fs';
async function typedArtifact(session:Session){
 const reference:ArtifactReference=await artifactOpen(session,{pane_id:'id',instance_id:'id',path:'report.html',kind:'html',stamp:artifactStamp(statSync('report.html',{bigint:true}))});
 const expiry:900000=reference.expires_in_ms;void expiry;
 await artifactClose(session,reference);
 // @ts-expect-error stamp must use BigIntStats.
 artifactStamp(statSync('report.html'));
 // @ts-expect-error caller cannot change the bearer path.
 reference.path='/ws';
}
void typedArtifact;
import {taskKinds,taskPrepare,taskStart,taskStatus,taskCancel,type TaskStatus,type TaskKind,type TaskRef} from '@sodashitsu/extension-sdk';
async function typedTask(session:Session){
 const kind:TaskKind='codex';
 const kinds=await taskKinds(session,{pane_id:'x',instance_id:'y'});kinds.kinds[0]?.available.valueOf();
 const prepared:TaskStatus=await taskPrepare(session,{pane_id:'x',instance_id:'y',kind,task_file:'task.md'});
 const reference:TaskRef={task_id:prepared.task_id};
 await taskStart(session,reference,{timeoutMs:1000});await taskStatus(session,reference);await taskCancel(session,reference);
 // @ts-expect-error Every current status field is readonly.
 prepared.state='started';
 // @ts-expect-error Only fixed interactive task kinds are supported.
 await taskPrepare(session,{pane_id:'x',instance_id:'y',kind:'shell',task_file:'task.md'});
 // @ts-expect-error No legacy or caller-supplied command fields.
 await taskPrepare(session,{pane_id:'x',instance_id:'y',kind,task_file:'task.md',program:'sh'});
 // @ts-expect-error Known task methods require an explicit reference object.
 await taskStart(session,'x');
}
void typedTask;

import {taskOperatorRequest, taskOperatorStatus, taskOperatorCancel, type TaskOperatorSummary} from '@sodashitsu/extension-sdk';
async function typedOperatorTask(session: Session) {
 const request: TaskOperatorSummary = await taskOperatorRequest(session, {
  pane_id:'pane', instance_id:'instance', kind:'codex', task_file:'.soda/app/task.md',
 });
 const id = {request_id:request.request_id};
 await taskOperatorStatus(session, id);
 await taskOperatorCancel(session, id);
 if (request.state === 'failed') request.failure.toUpperCase();
 // @ts-expect-error This operation only accepts the two operator-side engines.
 await taskOperatorRequest(session, {pane_id:'pane', instance_id:'instance', kind:'agy', task_file:'task.md'});
 // @ts-expect-error The receipt ID is not a task ID from the local start API.
 await taskOperatorStatus(session, {task_id:'local'});
}
void typedOperatorTask;

import {taskOperatorPrompt, taskOperatorPromptStatus, type TaskOperatorPromptReceipt} from '@sodashitsu/extension-sdk';
async function typedOperatorPrompt(session: Session) {
 const app = {pane_id:'pane', instance_id:'instance', request_id:'request'};
 const receipt:TaskOperatorPromptReceipt = await taskOperatorPrompt(session, {...app, task_file:'more.md'});
 const state:'queued'|'delivering'|'sent'|'failed'|'unknown' = receipt.state;
 await taskOperatorPromptStatus(session, {...app, instruction_id:receipt.instruction_id});
 // @ts-expect-error The lookup needs the original application target as well as the receipt IDs.
 await taskOperatorPromptStatus(session, {instruction_id:receipt.instruction_id, request_id:app.request_id});
 void state;
}
void typedOperatorPrompt;
