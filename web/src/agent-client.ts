/** One actual readonly HTTP promise. Local view intent is never execution authority. */
import {OperationError,type Phase} from './client';
import {projectDirectory} from './apps';
import {ProtocolError,object,uuid,type UUID} from './protocol';
import {AGENT_FRESH_MS,agentTarget,correlatedAgent,type AgentSnapshot,type AgentTarget} from './agent-observation';
export interface AgentTransport {
  readonly phase: Phase; readonly agentGeneration: number;
  agentObserve(target: AgentTarget, cancelled?: Promise<void>): Promise<AgentSnapshot>;
}
export interface AgentContext {
  readonly workspace: UUID; readonly pane: UUID; readonly run: UUID | null;
  readonly project: string | null; readonly running: boolean | null;
}
interface Reading {readonly context:AgentContext; readonly generation:number; readonly epoch:number; readonly cancel:()=>void; readonly cancelled:Promise<void>}
const codes=new Set(['agent_invalid','agent_not_found','agent_changed','agent_busy','agent_cancelled','agent_internal','unauthorized','forbidden','observation_limit','method_not_allowed','deadline','unavailable','stale_connection']);
const closingCodes=new Set(['agent_not_found','agent_changed','agent_cancelled','unauthorized','stale_connection']);
function safe(error:unknown):string {return error instanceof ProtocolError?'protocol_error':error instanceof OperationError&&codes.has(error.code)?error.code:'unavailable';}
function context(v:AgentContext|null):AgentContext|null {
  if(v===null)return null;
  const o=object(v,['workspace','pane','run','project','running']);
  const workspace=uuid(o.workspace),pane=uuid(o.pane),run=o.run===null?null:uuid(o.run),project=projectDirectory(o.project);
  if(workspace===pane||o.running!==null&&typeof o.running!=='boolean')throw new ProtocolError();
  if(run!==null)agentTarget({workspace_id:workspace,pane_id:pane,run_id:run});
  return Object.freeze({workspace,pane,run,project,running:o.running as boolean|null});
}
function same(a:AgentContext|null,b:AgentContext|null):boolean {
  return a===null?b===null:b!==null&&a.workspace===b.workspace&&a.pane===b.pane&&a.run===b.run&&a.project===b.project&&a.running===b.running;
}
export class AgentClient {
  #context:AgentContext|null=null;#visible=false;#pageVisible=true;#ready=false;#epoch=-1;#generation=0;#disposed=false;
  #snapshot:AgentSnapshot|null=null;#problem:string|null=null;#stale=false;#intent=false;#reading:Reading|null=null;
  #timer:ReturnType<typeof setTimeout>|null=null;#started=0;#deadline=0;
  readonly #jobs=new Set<Promise<void>>();#disposal:Promise<void>|null=null;
  constructor(readonly transport:AgentTransport,readonly changed:()=>void=()=>{},readonly now:()=>number=Date.now,
    readonly remoteClock=false){}
  get context():AgentContext|null{return this.#context;}
  get visible():boolean{return this.#visible;}
  get snapshot():AgentSnapshot|null{return this.#snapshot;}
  get problem():string|null{return this.#problem;}
  get stale():boolean{return this.#stale;}
  get generation():number{return this.#generation;}
  get canOpen():boolean{return !this.#disposed&&this.#pageVisible&&this.#ready&&this.transport.phase==='ready'&&this.transport.agentGeneration===this.#epoch&&this.#context!==null;}
  get available():boolean{return this.canOpen&&this.#visible&&this.#context!.run!==null&&this.#context!.running===true;}
  get waiting():boolean{return this.available&&(this.#intent||this.#reading!==null);}
  get canRefresh():boolean{return this.available&&this.#reading===null&&!this.#intent;}
  get reason():'no_target'|'not_running'|'unconfirmed'|null {
    if(!this.#context)return 'no_target';if(this.#context.running===false)return 'not_running';
    return this.#context.run===null||this.#context.running===null?'unconfirmed':null;
  }
  #clear():void {
    this.#snapshot=null;this.#problem=null;this.#stale=false;this.#started=0;this.#deadline=0;
    if(this.#timer!==null)clearTimeout(this.#timer);this.#timer=null;
  }
  #invalidate():void {this.#generation++;this.#intent=false;this.#reading?.cancel();this.#clear();}
  /** Every source/status publication reaches this before Vue may coalesce an ABA. Never opens. */
  update(input:AgentContext|null,pageVisible=true):void {
    if(this.#disposed)return;if(typeof pageVisible!=='boolean')throw new ProtocolError();
    const next=context(input),epoch=this.transport.agentGeneration,ready=this.transport.phase==='ready';
    if(same(next,this.#context)&&pageVisible===this.#pageVisible&&epoch===this.#epoch&&ready===this.#ready)return;
    this.#invalidate();this.#visible=false;this.#context=next;this.#pageVisible=pageVisible;this.#epoch=epoch;this.#ready=ready;this.changed();
  }
  open():void {
    if(!this.canOpen)throw new OperationError('unavailable');if(this.#visible)return;
    this.#invalidate();this.#visible=true;this.#intent=this.available;this.changed();this.#pump();
  }
  close():void {if(this.#disposed||!this.#visible)return;this.#invalidate();this.#visible=false;this.changed();}
  refresh():void {
    if(!this.available)throw new OperationError('unavailable');
    if(!this.canRefresh)throw new OperationError('agent_busy');
    this.#invalidate();this.#intent=true;this.changed();this.#pump();
  }
  #current(read:Reading):boolean {
    return this.available&&this.#reading===read&&read.context===this.#context&&read.generation===this.#generation&&read.epoch===this.transport.agentGeneration;
  }
  #expire():void {
    if(this.#disposed||!this.#snapshot)return;
    const now=this.now(),remaining=this.#deadline-now;
    if(!Number.isSafeInteger(now)||now<this.#started||remaining<=0){this.#invalidate();this.#stale=true;this.changed();return;}
    const snapshot=this.#snapshot,generation=this.#generation;
    this.#timer=setTimeout(()=>{
      this.#timer=null;if(this.#disposed||snapshot!==this.#snapshot||generation!==this.#generation)return;
      this.#invalidate();this.#stale=true;this.changed();
    },Math.min(remaining,AGENT_FRESH_MS));
  }
  #pump():void {
    if(!this.available||this.#reading!==null||!this.#intent)return;
    let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});
    const read:Reading={context:this.#context!,generation:this.#generation,epoch:this.#epoch,cancel,cancelled};
    const target=agentTarget({workspace_id:read.context.workspace,pane_id:read.context.pane,run_id:read.context.run});
    this.#intent=false;this.#reading=read;
    const job=Promise.resolve().then(async()=>{
      try {
        if(!this.#current(read))return;
        const started=this.now();if(!Number.isSafeInteger(started)||started<0||started>Number.MAX_SAFE_INTEGER-AGENT_FRESH_MS)throw new ProtocolError();
        const raw=await this.transport.agentObserve(target,read.cancelled);
        if(!this.#current(read))return;
        const value=correlatedAgent(raw,target),now=this.now();
        const localDeadline=started+AGENT_FRESH_MS;
        const deadline=this.remoteClock?localDeadline:Math.min(value.expires_at,localDeadline);
        if(!Number.isSafeInteger(now)||now<started||now>=deadline){this.#stale=true;return;}
        if(value.status==='stale'){this.#stale=true;return;}
        this.#snapshot=value;this.#problem=null;this.#stale=false;this.#started=started;this.#deadline=deadline;this.#expire();
      }catch(error){
        if(this.#current(read)){
          this.#clear();this.#problem=safe(error);
          if(closingCodes.has(this.#problem)){const problem=this.#problem;this.#invalidate();this.#visible=false;this.#problem=problem;}
        }
      }finally{
        if(this.#reading===read)this.#reading=null;
        this.#jobs.delete(job);if(!this.#disposed){this.changed();this.#pump();}
      }
    });
    this.#jobs.add(job);this.changed();
  }
  /** Local invalidation signals cancel, but owns the actual promise through reader settlement. */
  dispose():Promise<void> {
    if(this.#disposal)return this.#disposal;this.#disposed=true;this.#invalidate();this.#visible=false;this.#context=null;
    this.#disposal=Promise.allSettled([...this.#jobs]).then(()=>{});return this.#disposal;
  }
}
