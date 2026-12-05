import {object, ProtocolError, text, uuid, type Document, type UUID} from './protocol';
export type Direction = 'previous' | 'next';
export type OrganizationRequest =
 | {op:'rename_workspace';workspace_id:UUID;expected_label:string;expected_group_id:UUID|null;label:string}
 | {op:'create_group';group_id:UUID;label:string}
 | {op:'rename_group';group_id:UUID;expected_label:string;label:string}
 | {op:'set_membership';workspace_id:UUID;expected_group_id:UUID|null;destination:{group_id:UUID;expected_label:string}|null}
 | {op:'delete_group';group_id:UUID;expected_label:string;expected_member_ids:UUID[]}
 | {op:'set_collapsed';group_id:UUID;expected_collapsed:boolean;collapsed:boolean}
 | {op:'move_workspace';workspace_id:UUID;expected_group_id:UUID|null;direction:Direction;expected_neighbor_id:UUID|null}
 | {op:'move_group';group_id:UUID;direction:Direction;expected_neighbor_id:UUID|null};
const label=(v:unknown)=>{const s=text(v,16384);if(s.includes('\0'))throw new ProtocolError();return s;};
const optId=(v:unknown)=>v===null?null:uuid(v);
const fields:Record<OrganizationRequest['op'],string[]>={rename_workspace:['workspace_id','expected_label','expected_group_id','label'],create_group:['group_id','label'],rename_group:['group_id','expected_label','label'],set_membership:['workspace_id','expected_group_id','destination'],delete_group:['group_id','expected_label','expected_member_ids'],set_collapsed:['group_id','expected_collapsed','collapsed'],move_workspace:['workspace_id','expected_group_id','direction','expected_neighbor_id'],move_group:['group_id','direction','expected_neighbor_id']};
export function organizationBody(request:OrganizationRequest):string {
 const op=request.op;if(!Object.hasOwn(fields,op))throw new ProtocolError();const r=object(request,['op',...fields[op]]);
 for(const k of ['workspace_id','group_id'])if(k in r)uuid(r[k]);
 for(const k of ['expected_group_id','expected_neighbor_id'])if(k in r)optId(r[k]);
 for(const k of ['label','expected_label'])if(k in r)label(r[k]);
 if(op==='create_group'&&!/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(request.group_id))throw new ProtocolError();
 if('direction' in r&&r.direction!=='previous'&&r.direction!=='next')throw new ProtocolError();
 for(const k of ['expected_collapsed','collapsed'])if(k in r&&typeof r[k]!=='boolean')throw new ProtocolError();
 if('destination' in r&&r.destination!==null){const d=object(r.destination,['group_id','expected_label']);uuid(d.group_id);label(d.expected_label);}
 if('expected_member_ids' in r){if(!Array.isArray(r.expected_member_ids)||r.expected_member_ids.length>8192)throw new ProtocolError();const ids=r.expected_member_ids.map(uuid);if(new Set(ids).size!==ids.length)throw new ProtocolError();}
 const body=JSON.stringify(request);if(new TextEncoder().encode(body).length>512*1024)throw new ProtocolError();return body;
}
export function targetId(r:OrganizationRequest):UUID{return 'workspace_id' in r?r.workspace_id:r.group_id;}
export function organizationSuccess(value:unknown,request:OrganizationRequest):'changed'|'unchanged'{const r=object(value,['status','op','result','target_id']);if(r.status!=='ok'||r.op!==request.op||uuid(r.target_id)!==targetId(request)||(r.result!=='changed'&&r.result!=='unchanged')||((request.op==='create_group'||request.op==='delete_group')&&r.result!=='changed'))throw new ProtocolError();return r.result;}
export function organizationRejection(status:number,value:unknown):string|null{try{const r=object(value,['status','code']);const codes:Record<number,string>={400:'invalid_input',401:'unauthorized',409:'target_changed',429:'busy',503:'save_failed'};return r.status==='rejected'&&r.code===codes[status]?r.code as string:null;}catch{return null;}}
export function organizationRows(document:Document|null,current:UUID|null){
 const snapshot=document?.snapshot;if(!snapshot)return [];
 const buckets=new Map<UUID|null,typeof snapshot.workspaces>();
 for(const w of snapshot.workspaces){const rows=buckets.get(w.group_id)??[];rows.push(w);buckets.set(w.group_id,rows);}
 return [...snapshot.groups.map(group=>({group,workspaces:group.collapsed?(buckets.get(group.id)??[]).filter(w=>w.id===current):(buckets.get(group.id)??[])})),{group:null,workspaces:buckets.get(null)??[]}];
}
