import { integer, object, ProtocolError, text, uuid } from './protocol';
import type { SystemResources, ResourceMonitorSnapshot, ResourceProcess } from '@sodashitsu/protocol';
const max=Number.MAX_SAFE_INTEGER, encoder=new TextEncoder();
function finite(value:unknown,min:number,maxValue:number):number {if(typeof value!=='number'||!Number.isFinite(value)||value<min||value>maxValue)throw new ProtocolError();return value;}
function nullable<T>(value:unknown,parse:(v:unknown)=>T):T|null{return value===null?null:parse(value);}
function safeText(value:unknown,maximum:number):string {const s=text(value,maximum);if(!s||/[\x00-\x1f\x7f]/.test(s))throw new ProtocolError();return s;}
function bound(value:unknown):void {if(encoder.encode(JSON.stringify(value)).length>256*1024)throw new ProtocolError();}
export function systemResources(value:unknown):SystemResources {
 const r=object(value,['version','sampled_at_ms','cpu_percent','cpu_count','physical_cpu_count','memory_total_bytes','memory_available_bytes','server_rss_bytes','uptime_seconds','load_average','hostname','is_wsl']);
 if(r.version!==1||typeof r.is_wsl!=='boolean')throw new ProtocolError();
 const count=(v:unknown)=>integer(v,1,0xffffffff),bytes=(v:unknown)=>integer(v,0,max);
 const total=nullable(r.memory_total_bytes,bytes),available=nullable(r.memory_available_bytes,bytes);
 if(total!==null&&available!==null&&available>total)throw new ProtocolError();
 let loadAverage:number[]|null=null;if(r.load_average!==null){if(!Array.isArray(r.load_average)||r.load_average.length!==3)throw new ProtocolError();loadAverage=r.load_average.map(v=>finite(v,0,max));}
 return {sampledAt:integer(r.sampled_at_ms,1,max),cpuPercent:nullable(r.cpu_percent,v=>finite(v,0,100)),cpuCount:nullable(r.cpu_count,count),physicalCpuCount:nullable(r.physical_cpu_count,count),memoryTotalBytes:total,memoryAvailableBytes:available,serverRssBytes:nullable(r.server_rss_bytes,bytes),uptimeSeconds:nullable(r.uptime_seconds,v=>finite(v,0,max)),loadAverage,hostname:nullable(r.hostname,v=>safeText(v,255)),isWsl:r.is_wsl};
}
export function resourceMonitor(value:unknown):ResourceMonitorSnapshot {
 bound(value);const r=object(value,['version','sampled_at_ms','system','processes','partial','warnings','apps_reported']);
 if(r.version!==1||typeof r.partial!=='boolean'||r.apps_reported!==false||!Array.isArray(r.processes)||r.processes.length>256||!Array.isArray(r.warnings)||r.warnings.length>16)throw new ProtocolError();
 const ids=new Set<string>();const processes=r.processes.map((value):ResourceProcess=>{
  const p=object(value,['id','start_identity','pid','parent_pid','name','group','label','source','platform','pane_id','cpu_percent','rss_bytes','threads']);
  const id=safeText(p.id,128),startIdentity=safeText(p.start_identity,128);if(ids.has(id))throw new ProtocolError();ids.add(id);
  if(p.source!=='server'||p.platform!=='linux'||!['server','agent','terminal','service'].includes(p.group as string))throw new ProtocolError();
  return {id,startIdentity,pid:integer(p.pid,1,0xffffffff),parentPid:integer(p.parent_pid,0,0xffffffff),name:safeText(p.name,128),group:p.group as ResourceProcess['group'],label:safeText(p.label,320),source:'server',platform:'linux',...(p.pane_id===null?{}:{paneId:uuid(p.pane_id)}),cpuPercent:nullable(p.cpu_percent,v=>finite(v,0,100000)),rssBytes:nullable(p.rss_bytes,v=>integer(v,0,max)),threads:nullable(p.threads,v=>integer(v,1,0xffffffff))};
 });
 return {sampledAt:integer(r.sampled_at_ms,1,max),system:systemResources(r.system),processes,warnings:r.warnings.map(w=>safeText(w,256)),partial:r.partial,appsReported:false};
}
