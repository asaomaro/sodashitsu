import { MachineClient } from '../src/machine-client';
import { scopeMatches, type MachineCatalog, type MachineScope } from '../src/machine-model';
import { MachineRecovery, MachineTransport } from '../src/machine-scope';
import type { PreparedMachine } from '../adopted/packages/web/src/actions/MachineSwitcher';

/** Root catalog and physical bindings only; selected view and login have separate owners. */
export class NativeMachineSwitch {
  private catalog: MachineCatalog | null = null;
  private active: MachineTransport | null = null;
  private closed = false;
  private scopeRetry:string|null=null;
  private requiresReselect=false;
  private readonly recovery: MachineRecovery;
  constructor(private readonly client: MachineClient, private readonly localId: string,
    private readonly resume: () => void, private readonly forceLocal: () => void,
    private readonly problem: (message:string) => void) {
    this.recovery = new MachineRecovery(() => this.restore(), () => this.needsRestore());
  }
  private row(id:string) { return this.catalog?.machines.find(value=>value.id===id); }
  private matches(scope:MachineScope):boolean {
    const catalog=this.catalog, row=this.row(scope.machine_id);
    return !!catalog && !!row && scopeMatches(scope,catalog.runtime_id,row);
  }
  async prepare(id:string, signal:AbortSignal, current:()=>boolean):Promise<PreparedMachine> {
    if (id===this.localId) return {kind:'local'};
    const catalog=this.catalog,row=this.row(id);
    if(!catalog||!row||!row.enabled||row.status!=='online')throw new Error('machine_unavailable');
    const scope=await this.client.open(catalog.runtime_id,row,signal);
    if(signal.aborted||!current()||!this.matches(scope))throw new Error('machine_changed');
    return {kind:'machine',scope,transport:new MachineTransport(scope)};
  }
  valid(id:string,target:PreparedMachine):boolean {
    return !this.closed && (target.kind==='local' ? id===this.localId :
      id===target.scope.machine_id && target.transport.identity===target.scope && this.matches(target.scope));
  }
  installed(target:PreparedMachine):void { this.active=target.kind==='machine'?target.transport:null;this.scopeRetry=null;this.requiresReselect=false; }
  ready(id:string):boolean { return id===this.localId ? this.active===null : !!this.active && this.active.identity.machine_id===id && !!this.active.connection; }
  observe(catalog:MachineCatalog|null):void {
    this.catalog=catalog;
    const transport=this.active;if(!transport)return;
    const identity=transport.identity, row=this.row(identity.machine_id);
    if(catalog && (!row||!row.enabled || catalog.runtime_id!==identity.runtime_id || row.profile_generation!==identity.profile_generation ||
       row.peer_instance_id && row.peer_instance_id!==identity.peer_instance_id)) {
      transport.suspend();this.forceLocal();return;
    }
    if(!catalog || !row || row.status!=='online' || row.connection_id!==transport.connection)transport.suspend();
    if(this.needsRestore())void this.recovery.request();
  }
  scopeExpired():void {
    if(!this.active || this.requiresReselect)return;
    const stamp=this.active.connection ?? this.active.identity.connection_id;
    if(this.scopeRetry===stamp){this.problem('接続先を選び直してください。');return;}
    this.scopeRetry=stamp;this.active.suspend();
    if(this.needsRestore())void this.recovery.request();
  }
  /** Capture only a currently validated physical connection; no inferred identity. */
  capturePreviewRemote():{machine_id:string;scope_id:string;connection_id:string;current:()=>boolean}|undefined {
    const transport=this.active, connection=transport?.connection;
    if(!transport||!connection||this.closed)return;
    const identity=transport.identity;
    const current=()=>!this.closed&&this.active===transport&&transport.connection===connection&&
      this.matches({...identity,connection_id:connection});
    if(!current())return;
    return {machine_id:identity.machine_id,scope_id:identity.scope_id,connection_id:connection,current};
  }
  captureDesktopRemote():{machine_id:string;scope_id:string;connection_id:string;current:()=>boolean}|undefined {
    const active=this.active, captured=this.capturePreviewRemote();
    if(!active || !captured || !active.capabilities?.includes('desktop-view-v1'))return;
    return {...captured,current:()=>captured.current()&&this.active===active&&active.capabilities?.includes('desktop-view-v1')===true};
  }
  captureCdpRemote():{machine_id:string;scope_id:string;connection_id:string;current:()=>boolean}|undefined {
    const active=this.active,captured=this.capturePreviewRemote();
    if(!active || !captured || !active.capabilities?.includes('cdp-view-v1'))return;
    return {...captured,current:()=>captured.current()&&this.active===active&&active.capabilities?.includes('cdp-view-v1')===true};
  }
  private needsRestore():boolean {
    const t=this.active, c=this.catalog, row=t&&this.row(t.identity.machine_id);
    return !this.requiresReselect&&!!t&&!!c&&!!row&&row.enabled&&row.status==='online'&&!t.connection&&c.runtime_id===t.identity.runtime_id &&
      row.profile_generation===t.identity.profile_generation&&row.peer_instance_id===t.identity.peer_instance_id;
  }
  private async restore():Promise<void> {
    const t=this.active,c=this.catalog,row=t&&this.row(t.identity.machine_id);
    if(!t||!c||!row||!this.needsRestore())return;
    try {
      const scope=await this.client.open(c.runtime_id,row);
      if(this.active!==t||!this.matches(scope))return;
      if(!t.rebind(scope)){this.requiresReselect=true;this.problem('接続先の作業セッションが変わりました。接続先を選び直してください。');return;}
      this.resume();
    } catch {if(this.active===t)this.problem('接続先を再接続できません。');}
  }
  clear():void {this.closed=true;this.catalog=null;this.active?.suspend();this.active=null;}
  reset():void {this.catalog=null;this.active=null;this.closed=false;this.requiresReselect=false;this.scopeRetry=null;}
}
