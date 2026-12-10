import type { AccountCostResult } from '@sodashitsu/protocol';

/** One bounded continuation per visible selection. The 30-second budget limits
 * starting another request; an already-sent request retains its own timeout.
 * Invalidating resolves the pending retry timer. */
export class AccountCostLoader {
  private generation = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private wake: (()=>void) | null = null;
  invalidate(): void {
    this.generation++;
    if(this.timer !== null) clearTimeout(this.timer);
    this.timer=null; const wake=this.wake; this.wake=null; wake?.();
  }
  async load(read:(current:()=>boolean)=>Promise<AccountCostResult>, visible:()=>boolean,
    publish:(value:AccountCostResult)=>void, failed:()=>void, finished:()=>void):Promise<void> {
    this.invalidate(); const generation=this.generation, deadline=Date.now()+30_000;
    const current=()=>generation===this.generation && visible();
    try {
      for(let count=0;count<20 && Date.now()<deadline && current();count++) {
        let value:AccountCostResult;
        try { value=await read(current); }
        catch(error) {
          if(!current()) return;
          if(typeof error !== 'object' || error===null || !('code' in error) || error.code!=='busy' && error.code!=='capacity') { failed(); return; }
          await this.pause(); continue;
        }
        if(!current()) return;
        publish(value);
        if(!value.scanning) return;
        await this.pause();
      }
      if(current()) failed();
    } finally { if(current()) finished(); }
  }
  private pause():Promise<void> {
    return new Promise(resolve=>{ this.wake=resolve; this.timer=setTimeout(()=>{this.timer=null;this.wake=null;resolve();},250); });
  }
}
