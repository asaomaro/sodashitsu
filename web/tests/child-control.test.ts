import { expect, it } from 'vitest';
import { childControl, childSend } from '../src/child-control';
const lease='11111111-1111-4111-8111-111111111111';
it('decodes only coherent native capability tuples',()=>{
  expect(childControl({version:1,mode:'direct',reason:'ready',lease_id:lease,expires_at_ms:42})).toEqual({mode:'direct',reason:'ready',leaseId:lease,expiresAt:42});
  expect(childControl({version:1,mode:'parent_draft',reason:'transport_unavailable',lease_id:null,expires_at_ms:null}).mode).toBe('parent-draft');
  for(const value of [{version:1,mode:'direct',reason:'ready',lease_id:null,expires_at_ms:42},{version:1,mode:'parent_draft',reason:'transport_unavailable',lease_id:lease,expires_at_ms:null},{version:2,mode:'direct',reason:'ready',lease_id:lease,expires_at_ms:42}])expect(()=>childControl(value)).toThrow();
});
it('preserves accepted, rejected, and unknown without inventing an acknowledgement',()=>{
  expect(childSend({version:1,status:'accepted',reason:'accepted',turn_id:'turn-1'})).toEqual({status:'accepted',reason:'accepted',turnId:'turn-1'});
  expect(childSend({version:1,status:'delivery_unknown',reason:'delivery_unknown',turn_id:null}).status).toBe('delivery-unknown');
  expect(childSend({version:1,status:'rejected',reason:'scope_expired',turn_id:null})).toEqual({status:'rejected',reason:'scope-expired'});
  for(const value of [{version:1,status:'accepted',reason:'accepted',turn_id:null},{version:1,status:'delivery_unknown',reason:'accepted',turn_id:null},{version:1,status:'rejected',reason:'scope_expired',turn_id:'turn'}])expect(()=>childSend(value)).toThrow();
});
