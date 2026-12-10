import type { ReportRef } from '../src/session-tools';
import type { NativeComposition } from './native-composition';
import type { SubagentUsageState } from '@sodashitsu/client-core';

/** Owns a usage-only selection and a single visible read, independent of transcript selection. */
export class NativeChildUsage {
  private readonly owner: ReturnType<NativeComposition['childUsageTarget']>;
  private readonly connection: () => boolean;
  private selection: string | null = null; private opening = false; private dead = false; private inflight = false;
  private timer: ReturnType<typeof setInterval> | undefined;
  private removeListener: () => void;
  private value: SubagentUsageState = {result:null,loading:false,failed:false};
  constructor(private readonly native:NativeComposition, private readonly pane:string, private readonly agent:string,
    private readonly revision:string, startedAt:number|undefined, private readonly changed:(state:SubagentUsageState)=>void, private readonly visible:()=>boolean, private readonly history?:{source:ReportRef;entryId:string}, private readonly birthWitness?:string) {
    this.owner=birthWitness === undefined ? native.childUsageTarget(pane,agent,revision,startedAt,history?.source) : native.childUsageTarget(pane,agent,revision,startedAt,history?.source,birthWitness); this.connection=native.client.localManagementConnection();
    this.removeListener=native.onReportedSessionChanged(id=>{if(id===pane && !this.current())this.dispose();});
  }
  private current():boolean {return !this.dead && this.connection() && !!this.owner?.current();}
  private set(value:SubagentUsageState):void {this.value=value;this.changed(value);}
  start():void {if(this.dead||this.timer!==undefined)return;this.timer=setInterval(()=>void this.refresh(),10000);void this.refresh();}
  async refresh():Promise<void> {
    if(!this.current()){this.dispose();return;}
    if(this.inflight||!this.visible())return;
    this.inflight=true;this.set({...this.value,loading:true,failed:false});
    try {
      if(!this.selection) {
        if(this.opening || !this.owner?.before())throw new Error('selection unavailable');
        this.opening=true;
        try {const id=this.history ? await this.native.client.openChildHistory('usage',this.owner.pane,this.agent,this.revision,this.history.entryId,()=>!this.dead&&!!this.owner?.before(),this.connection) : await (this.birthWitness === undefined ? this.native.client.openChildUsage(this.owner.pane,this.agent,this.revision,()=>!this.dead&&!!this.owner?.before(),this.connection) : this.native.client.openChildUsage(this.owner.pane,this.agent,this.revision,()=>!this.dead&&!!this.owner?.before(),this.connection,this.birthWitness));
          if(!this.current()){if(this.connection())void this.native.client.closeChildTranscript(id,this.connection).catch(()=>{});return;}
          this.selection=id;
        } catch(error) {
          const code=(error as {code?:string}|null)?.code;
          // Only a definite admission rejection may be tried at a later visible poll.
          if(code==='busy'||code==='capacity')this.opening=false;
          throw error;
        }
      }
      const result=await this.native.client.readChildUsage(this.selection!,this.agent,()=>this.current());
      if(this.current()&&this.visible())this.set({result:result.result,loading:false,failed:false});
    } catch {if(this.current()&&this.visible())this.set({result:null,loading:false,failed:true});}
    finally {this.inflight=false;if(!this.dead&&this.value.loading)this.set({...this.value,loading:false});}
  }
  dispose():void {if(this.dead)return;this.dead=true;clearInterval(this.timer);this.removeListener();const id=this.selection;this.selection=null;if(id&&this.connection())void this.native.client.closeChildTranscript(id,this.connection).catch(()=>{});this.set({result:null,loading:false,failed:false});}
}
