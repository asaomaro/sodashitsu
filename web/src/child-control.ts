import { integer, object, ProtocolError, uuid } from './protocol';
export type ChildControl = {mode:'direct';reason:'ready';leaseId:string;expiresAt:number} | {mode:'parent-draft';reason:'transport-unavailable'};
export type ChildSend = {status:'accepted';reason:'accepted';turnId:string} | {status:'rejected';reason:'scope-expired'|'request-conflict'|'target-busy'|'transport-unavailable'} | {status:'delivery-unknown';reason:'delivery-unknown'};
export function childControl(value:unknown):ChildControl {
  const r=object(value,['version','mode','reason','lease_id','expires_at_ms']);
  if(r.version!==1)throw new ProtocolError();
  if(r.mode==='direct'&&r.reason==='ready')return {mode:'direct',reason:'ready',leaseId:uuid(r.lease_id),expiresAt:integer(r.expires_at_ms,0,Number.MAX_SAFE_INTEGER)};
  if(r.mode==='parent_draft'&&r.reason==='transport_unavailable'&&r.lease_id===null&&r.expires_at_ms===null)return {mode:'parent-draft',reason:'transport-unavailable'};
  throw new ProtocolError();
}
export function childSend(value:unknown):ChildSend {
  const r=object(value,['version','status','reason','turn_id']);
  if(r.version!==1)throw new ProtocolError();
  if(r.status==='accepted'&&r.reason==='accepted'&&typeof r.turn_id==='string'&&/^[A-Za-z0-9_-]{1,128}$/.test(r.turn_id))return {status:'accepted',reason:'accepted',turnId:r.turn_id};
  if(r.status==='delivery_unknown'&&r.reason==='delivery_unknown'&&r.turn_id===null)return {status:'delivery-unknown',reason:'delivery-unknown'};
  if(r.status==='rejected'&&r.turn_id===null) {
    switch(r.reason) {
      case 'scope_expired':return {status:'rejected',reason:'scope-expired'};
      case 'request_conflict':return {status:'rejected',reason:'request-conflict'};
      case 'target_busy':return {status:'rejected',reason:'target-busy'};
      case 'transport_unavailable':return {status:'rejected',reason:'transport-unavailable'};
    }
  }
  throw new ProtocolError();
}
