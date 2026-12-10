import { expect, it } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { useWorkspaceToolsStore } from '../adopted/packages/web/src/store/workspaceTools';

it('isolates colliding selections and late draft writes, and reset detaches old buckets',()=>{
 setActivePinia(createPinia());const store=useWorkspaceToolsStore();
 const local=store.forRealm({kind:'local'}),remote=store.forRealm({kind:'machine',scopeId:'11111111-1111-4111-8111-111111111111'});
 local.forTab('same').path='local.txt';remote.forTab('same').path='remote.txt';
 local.drafts.same={text:'late local',loaded:'',version:'v'};
 expect(remote.forTab('same').path).toBe('remote.txt');expect(remote.drafts.same).toBeUndefined();expect(store.hasDrafts()).toBe(true);
 store.reset();local.drafts.same={text:'after logout',loaded:'',version:'v'};
 expect(store.hasDrafts()).toBe(false);expect(store.forRealm({kind:'local'}).forTab('same').path).toBe('');
});

it('bounds buckets without evicting leased or dirty realms, and detaches leased buckets on reset',()=>{
 setActivePinia(createPinia());const store=useWorkspaceToolsStore();
 const scopes=Array.from({length:65},(_,i)=>({kind:'machine' as const,scopeId:`scope-${i}`}));
 const leases=scopes.slice(0,64).map(realm=>store.forRealm(realm));
 expect(()=>store.forRealm(scopes[64]!)).toThrow('workspace_realm_limit');
 leases[0]!.drafts.key={text:'kept',loaded:'',version:'v'};leases[0]!.release();
 expect(()=>store.forRealm(scopes[64]!)).toThrow('workspace_realm_limit');
 leases[1]!.release();const added=store.forRealm(scopes[64]!);
 expect(leases[0]!.drafts.key?.text).toBe('kept');
 store.reset();leases[2]!.drafts.key={text:'late',loaded:'',version:'v'};leases[2]!.release();
 expect(store.hasDrafts()).toBe(false);const next=store.forRealm(scopes[2]!);expect(next.drafts.key).toBeUndefined();
 next.release();added.release();for(const lease of leases)lease.release();
});
