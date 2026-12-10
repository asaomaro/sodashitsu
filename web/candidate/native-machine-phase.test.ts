import { expect, it, vi } from 'vitest';
import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import { NativeComposition } from './native-composition';
const capture=vi.hoisted(()=>({phase:null as null | ((phase:string)=>void)}));
vi.mock('../src/client',()=>({OperationError:class extends Error {},Client:class {
 phase='auth_required';filesGeneration=1;connectionId=null;statuses=new Map();
 constructor(hooks:{phase:(phase:string)=>void}){capture.phase=hooks.phase;}
 enableGraphLimitNotices(){}
}}));
it('keeps the remote sidebar reconnecting on scoped auth expiry without issuing root auth UI',()=>{
 const connectionState=vi.fn(),auth=vi.fn(),expired=vi.fn();
 const composition=new NativeComposition({onConnectionState:connectionState,onAuthRequired:auth} as unknown as StoreAdapter,()=>null,undefined,undefined,()=>false);
 composition.setRemoteAuthExpired(expired);capture.phase!('auth_required');
 expect(expired).toHaveBeenCalledOnce();expect(connectionState).toHaveBeenCalledWith('reconnecting');expect(auth).not.toHaveBeenCalled();
});
