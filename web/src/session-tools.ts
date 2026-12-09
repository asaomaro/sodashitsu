import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
export interface ReportRef { kind: 'claude'|'codex'|'copilot'|'agy'|'muse'|'grok'|'cursor'; session_id: string; report_revision: UUID }
export interface NoteFields { title: string; body: string; tags: string[]; group: string }
export interface Note extends NoteFields { id: UUID; revision: number; created_at_ms: number; updated_at_ms: number }
export interface Notes { source: ReportRef; notes: Note[] }
export interface Todos { source: ReportRef; state: 'available'|'unavailable'; partial: boolean; items: {id:string;text:string;status:'pending'|'in_progress'|'completed';description?:string}[]; reason?: 'no_record'|'unsupported'|'unreadable'|'limited' }
const bytes = (v: unknown) => new TextEncoder().encode(JSON.stringify(v)).length;
function budget(v: unknown): void { let nodes=0; const visit=(x:unknown,depth:number):void=>{if(++nodes>8192||depth>12)throw new ProtocolError();if(x&&typeof x==='object')for(const value of Object.values(x))visit(value,depth+1);};visit(v,1); }
function array(v: unknown, max: number): unknown[] { if (!Array.isArray(v) || v.length > max) throw new ProtocolError(); return v; }
export function reportIdentity(v: unknown): Pick<ReportRef, 'kind' | 'session_id'> {
  const r=object(v,['kind','session_id']);
  if (r.kind !== 'claude' && r.kind !== 'codex' && r.kind !== 'copilot' && r.kind !== 'agy' && r.kind !== 'muse' && r.kind !== 'grok' && r.kind !== 'cursor') throw new ProtocolError();
  const id=text(r.session_id,128); if (!/^[A-Za-z0-9_-]+$/.test(id)) throw new ProtocolError();
  if ((r.kind === 'copilot' || r.kind === 'agy' || r.kind === 'grok' || r.kind === 'cursor') && (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id) || /^0{8}-0{4}-0{4}-0{4}-0{12}$/.test(id))) throw new ProtocolError();
  if (r.kind === 'muse' && !/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(id)) throw new ProtocolError();
  return {kind:r.kind,session_id:id};
}
export function reportRef(v: unknown): ReportRef {
  const r=object(v,['kind','session_id','report_revision']);
  return {...reportIdentity({kind:r.kind,session_id:r.session_id}),report_revision:uuid(r.report_revision)};
}
export function sameSource(a: ReportRef, b: ReportRef): boolean { return a.kind===b.kind && a.session_id===b.session_id && a.report_revision===b.report_revision; }
export function fields(v: unknown): NoteFields {
  const r=object(v,['title','body','tags','group']); const title=text(r.title,800), body=text(r.body,128*1024), group=text(r.group,400);
  const tags=array(r.tags,20).map(t=>text(t,240));
  if (!title || title!==title.trim() || [...title].length>200 || group!==group.trim() || [...group].length>100 || tags.some(t=>!t || t!==t.trim() || [...t].length>60) || new Set(tags).size!==tags.length || bytes(r)>256*1024) throw new ProtocolError();
  return {title,body,tags,group};
}
function note(v: unknown): Note { const r=object(v,['id','revision','created_at_ms','updated_at_ms','title','body','tags','group']); if(bytes(r)>256*1024) throw new ProtocolError(); return {id:uuid(r.id),revision:integer(r.revision,1,Number.MAX_SAFE_INTEGER),created_at_ms:integer(r.created_at_ms,0,Number.MAX_SAFE_INTEGER),updated_at_ms:integer(r.updated_at_ms,0,Number.MAX_SAFE_INTEGER),...fields({title:r.title,body:r.body,tags:r.tags,group:r.group})}; }
export function notes(v: unknown, expected: ReportRef, saved=false): Notes & {saved_id?:UUID} {
  budget(v); const r=object(v,saved?['source','notes','saved_id']:['source','notes']); const source=reportRef(r.source); if(!sameSource(source,expected)) throw new ProtocolError();
  const list=array(r.notes,200).map(note); if(new Set(list.map(n=>n.id)).size!==list.length || bytes(v)>784*1024) throw new ProtocolError();
  const saved_id=saved?uuid(r.saved_id):undefined; if(saved_id && !list.some(n=>n.id===saved_id)) throw new ProtocolError(); return {source,notes:list,...(saved_id?{saved_id}:{})};
}
export function todos(v: unknown, expected: ReportRef): Todos {
  budget(v); const raw=v as Record<string,unknown>; const r=object(v,raw && Object.hasOwn(raw,'reason')?['source','state','partial','items','reason']:['source','state','partial','items']); const source=reportRef(r.source);
  if(!sameSource(source,expected) || typeof r.partial!=='boolean' || (r.state!=='available' && r.state!=='unavailable') || bytes(v)>512*1024) throw new ProtocolError();
  const items=array(r.items,500).map((v): Todos['items'][number]=>{const raw=v as Record<string,unknown>; const x=object(v,raw && Object.hasOwn(raw,'description')?['id','text','status','description']:['id','text','status']); const id=text(x.id,100), value=text(x.text,4000); if(!id || (x.status!=='pending' && x.status!=='in_progress' && x.status!=='completed')) throw new ProtocolError(); return {id,text:value,status:x.status,...(Object.hasOwn(x,'description')?{description:text(x.description,4000)}:{})};});
  if(r.state==='available' && Object.hasOwn(r,'reason') || r.state==='unavailable' && (items.length!==0 || !['no_record','unsupported','unreadable','limited'].includes(r.reason as string))) throw new ProtocolError();
  return {source,state:r.state,partial:r.partial,items,...(r.state==='unavailable'?{reason:r.reason as Todos['reason']}:{})};
}
export function toolsSubscription(v:unknown,id:UUID): ReportRef|null { const r=object(v,['subscription_id','source']); if(uuid(r.subscription_id)!==id) throw new ProtocolError(); return r.source===null?null:reportRef(r.source); }
