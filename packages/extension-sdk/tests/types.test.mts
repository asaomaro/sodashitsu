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
