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
