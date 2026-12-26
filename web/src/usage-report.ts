import { UsageAssessment, UsageReportDocument, type UsageReport, type UsageInsightsParams } from '@sodashitsu/protocol';
import { integer, object, ProtocolError } from './protocol';
import { insightParams } from './usage-insights';
import { accountCostKey } from './agent-usage-accounts';

export type ReportRunner = 'claude'|'codex'|'muse'|'agy'|'copilot'|'grok'|'cursor';
const reportRunners: readonly ReportRunner[] = ['claude','codex','muse','agy','copilot','grok','cursor'];
export interface NativeReportRequest {kind:ReportRunner;model:string;accountKey:string|null;insights:UsageInsightsParams|null}
export function usageReportParams(input:NativeReportRequest) {
 if(!reportRunners.includes(input.kind))throw new ProtocolError();
 const model=input.model;if(typeof model!=='string'||model.length>100||(model!==''&&(!/^[A-Za-z0-9]/.test(model)||/[^A-Za-z0-9._:/@+\-]/.test(model))))throw new ProtocolError();
 return {settings:{kind:input.kind,model:model||null},account_key:input.accountKey===null?null:accountCostKey(input.accountKey),insights:input.insights===null?null:insightParams(input.insights)};
}
function optionalShape(v:unknown,required:readonly string[],optional:readonly string[]) {
 if(!v||typeof v!=='object'||Array.isArray(v))throw new ProtocolError();
 const keys=Object.keys(v);if(required.some(k=>!Object.hasOwn(v,k))||keys.some(k=>!required.includes(k)&&!optional.includes(k)))throw new ProtocolError();
 return v as Record<string,unknown>;
}
function document(v:unknown) {
 const row=optionalShape(v,['summary','work','patterns','recommendations','limitations'],['assessment']);
 const rows=(v:unknown,max:number,keys:string[])=>{if(!Array.isArray(v)||v.length>max)throw new ProtocolError();for(const x of v)object(x,keys);};
 rows(row.work,12,['agent','workspace','status','description','evidence']);
 rows(row.patterns,8,['title','detail']);rows(row.recommendations,8,['priority','title','detail']);
 if(!Array.isArray(row.limitations)||row.limitations.length>12)throw new ProtocolError();
 if(Object.hasOwn(row,'assessment')) {
  const assessment=object(row.assessment,['criteria']);
  if(!Array.isArray(assessment.criteria)||assessment.criteria.length>5)throw new ProtocolError();
  for(const value of assessment.criteria) {
   const item=optionalShape(value,['id','score','reason','improvement','priority'],['evidenceRef','evidenceQuote']);
   if(item.score!==null && (typeof item.evidenceRef!=='string'||typeof item.evidenceQuote!=='string'||item.evidenceQuote.length<4))throw new ProtocolError();
  }
  if(!UsageAssessment.safeParse(row.assessment).success)throw new ProtocolError();
 }
 const parsed=UsageReportDocument.safeParse(v);if(!parsed.success)throw new ProtocolError();return parsed.data;
}
const number=(v:unknown,max:number)=>{if(typeof v!=='number'||!Number.isFinite(v)||v<0||v>max)throw new ProtocolError();return v;};
const nullable=(v:unknown,read:(value:unknown)=>number)=>v===null?undefined:read(v);
export function usageReportReply(v:unknown,kind:ReportRunner):UsageReport {
 if(new TextEncoder().encode(JSON.stringify(v)).length>1024*1024)throw new ProtocolError();
 const row=object(v,['version','document','text','kind','model','updated_at_ms','metrics']);
 if(row.version!==1||row.kind!==kind||typeof row.text!=='string'||row.text.length>128*1024||!(row.model===null||typeof row.model==='string'&&row.model.length<=100&&/^[A-Za-z0-9][A-Za-z0-9._:/@+\-]*$/.test(row.model)))throw new ProtocolError();
 const doc=document(row.document), m=object(row.metrics,['tokens','tool_calls','sub_ratio','cache_ratio','cost_usd']);
 const tokens=nullable(m.tokens,v=>integer(v,0,Number.MAX_SAFE_INTEGER)),toolCalls=nullable(m.tool_calls,v=>integer(v,0,Number.MAX_SAFE_INTEGER));
 const subRatio=nullable(m.sub_ratio,v=>number(v,100)),cacheRatio=nullable(m.cache_ratio,v=>number(v,100)),costUsd=nullable(m.cost_usd,v=>number(v,4_864_000_000_000));
 return {document:doc,text:row.text,kind,model:row.model??'',updatedAt:integer(row.updated_at_ms,0,Number.MAX_SAFE_INTEGER),metrics:{...(tokens===undefined?{}:{tokens}),...(toolCalls===undefined?{}:{toolCalls}),...(subRatio===undefined?{}:{subRatio}),...(cacheRatio===undefined?{}:{cacheRatio}),...(costUsd===undefined?{}:{costUsd})}};
}
