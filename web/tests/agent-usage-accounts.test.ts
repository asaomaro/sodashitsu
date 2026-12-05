import {expect,it} from 'vitest';
import {accountSnapshot} from '../src/agent-usage-accounts';
const win={label:'5 時間',used_percent:0,resets_at_ms:null,window_minutes:300,used_usd:null,limit_usd:null};
const account={key:'0123456789abcdef',kind:'codex',label:'codex',plan:null,source:'rollout',recorded_at_ms:null,observed_at_ms:40,windows:[win]};
const body={version:1,accounts:[account],partial:false,scanning:false,observed_at_ms:80};
it('keeps real zero, missing fields, and the account observation time on cache hits',()=>{
 expect(accountSnapshot(body).accounts[0]).toMatchObject({asOf:40,windows:[{usedPct:0,windowMinutes:300}]});
 expect(accountSnapshot({...body,observed_at_ms:100}).accounts[0]?.asOf).toBe(40);
 expect(accountSnapshot({...body,accounts:[{...account,recorded_at_ms:25}]}).accounts[0]?.asOf).toBe(25);
 expect(accountSnapshot({...body,accounts:[{...account,recorded_at_ms:0}]}).accounts[0]?.asOf).toBe(40);
});
it('rejects malformed or oversized account snapshots without inventing quota',()=>{
 for(const bad of [{...body,version:2},{...body,accounts:[account,account]},{...body,accounts:[{...account,windows:[{...win,used_percent:100001}]}]},{...body,accounts:[{...account,source:'statusline'}]},{...body,accounts:[{...account,windows:[{...win,resets_at_ms:-1}]}]}])expect(()=>accountSnapshot(bad)).toThrow();
 expect(accountSnapshot({...body,accounts:[],scanning:true}).scanning).toBe(true);
});

it('retains an actual Claude percentage above the Codex source cap',()=>{
 const result=accountSnapshot({...body,accounts:[{...account,kind:'claude',source:'statusline',windows:[{...win,used_percent:2500}]}]});
 expect(result.accounts[0]?.windows[0]?.usedPct).toBe(2500);
});
