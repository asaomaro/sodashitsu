import { OperationError, type Client } from '../src/client';
import { isWebField, webPreferences, type ViewerTabPreference, type WebField, type WebPreferences, type WebValues } from '../src/web-preferences';

export interface ViewerCatalogPort {
  observe(listener:(rows:ViewerTabPreference[]|null)=>void):()=>void;
  mutate(change:(rows:ViewerTabPreference[])=>ViewerTabPreference[]):Promise<ViewerTabPreference[]>;
  refresh():void;
}
function sameViewerRows(a:readonly ViewerTabPreference[],b:readonly ViewerTabPreference[]):boolean {
  return a.length===b.length && a.every((row,i)=>{
    const other=b[i];return !!other && row.id===other.id && row.machineId===other.machineId &&
      row.workspaceId===other.workspaceId && row.kind===other.kind && row.label===other.label;
  });
}
type ViewerWork = {change:(rows:ViewerTabPreference[])=>ViewerTabPreference[];resolve:(rows:ViewerTabPreference[])=>void;reject:(error:Error)=>void};
/** One in-flight save; notifications cause a read after it settles, never an automatic replay. */
export class WebPreferencesController {
  private generation = 0;
  private snapshot: WebPreferences | null = null;
  private pending = false;
  private dirty = false;
  private queued: WebValues = {};
  private viewerQueue:ViewerWork[]=[];
  private viewerActive:ViewerWork|null=null;
  private viewerListeners=new Set<(rows:ViewerTabPreference[]|null)=>void>();
  private viewerRows():ViewerTabPreference[]|null { return this.snapshot ? (this.snapshot.values.viewerTabs ?? []).map(row=>({...row})) : null; }
  private publish():void { const rows=this.viewerRows();for(const listener of [...this.viewerListeners])listener(rows?.map(row=>({...row})) ?? null); }
  readonly viewerCatalog:ViewerCatalogPort={
    refresh:()=>this.changed(),
    observe:listener=>{this.viewerListeners.add(listener);listener(this.viewerRows());return ()=>this.viewerListeners.delete(listener);},
    mutate:change=>{
      if(!this.snapshot || !this.client.connectionId || this.client.phase!=='ready')return Promise.reject(new OperationError('stale_connection'));
      if(this.viewerQueue.length>=32)return Promise.reject(new OperationError('busy'));
      const promise=new Promise<ViewerTabPreference[]>((resolve,reject)=>this.viewerQueue.push({change,resolve,reject}));
      this.pump(this.generation);return promise;
    },
  };
  private retireViewers():void {
    for(const work of this.viewerQueue.splice(0))work.reject(new OperationError('stale_connection'));
    if(this.viewerActive){this.viewerActive.reject(new OperationError('outcome_unknown'));this.viewerActive=null;}
  }
  private pump(generation:number):void {
    if(generation!==this.generation||this.pending||!this.snapshot||!this.client.connectionId||this.client.phase!=='ready')return;
    if(this.dirty){void this.read(generation);return;}
    const work=this.viewerQueue.shift();if(work){void this.viewerWrite(generation,work);return;}
    if(Object.keys(this.queued).length)void this.flush(generation);
  }
  private async viewerWrite(generation:number,work:ViewerWork):Promise<void> {
    const snapshot=this.snapshot!,connection=this.client.connectionId!;
    let rows:ViewerTabPreference[];
    try {
      rows=work.change((snapshot.values.viewerTabs??[]).map(row=>({...row})));
      rows=webPreferences({revision:null,values:{viewerTabs:rows}}).values.viewerTabs!;
    } catch(error) {work.reject(error instanceof Error?error:new OperationError('invalid_input'));this.pump(generation);return;}
    this.pending=true;this.viewerActive=work;
    try {
      const saved=await this.client.patchWebPreferences({expected_revision:snapshot.revision,set:{viewerTabs:rows},reset:[]});
      if(generation!==this.generation||connection!==this.client.connectionId||this.viewerActive!==work)throw new OperationError('outcome_unknown');
      if(!sameViewerRows(saved.values.viewerTabs??[],rows))throw new OperationError('outcome_unknown');
      this.snapshot=saved;this.apply(saved.values,Object.keys(this.queued).length>0);this.publish();work.resolve(rows.map(row=>({...row})));
    } catch(error) {
      if(generation===this.generation && this.viewerActive===work){
        this.snapshot=null;this.dirty=true;this.publish();
        work.reject(error instanceof OperationError && error.code==='conflict' ? error : new OperationError('outcome_unknown'));
      }
    } finally {
      if(this.viewerActive===work)this.viewerActive=null;
      if(generation===this.generation){this.pending=false;if(this.dirty||!this.snapshot){if(this.client.connectionId)void this.read(generation);else for(const queued of this.viewerQueue.splice(0))queued.reject(new OperationError('stale_connection'));}else this.pump(generation);}
    }
  }
  constructor(private readonly client: Client, private readonly apply: (values: WebValues, preview: boolean) => void,
    private readonly notice: (message: string) => void) {}

  open(): void { this.retireViewers();this.generation++; this.snapshot = null; this.pending = false; this.dirty = false; this.queued = {};this.publish(); void this.read(this.generation); }
  close(): void {
    this.retireViewers();this.generation++;
    if (this.pending) this.notice('設定の保存結果を確認できません。再接続後に現在値を確認してください');
    this.snapshot = null; this.pending = false; this.dirty = false; this.queued = {};this.publish();
  }
  changed(): void {
    this.dirty = true;
    if (!this.pending) void this.read(this.generation);
  }
  write(patch: Record<string, unknown>): void {
    const changes = Object.fromEntries(Object.entries(patch).filter(([key]) => key !== 'viewerTabs' && isWebField(key))) as WebValues;
    if (!Object.keys(changes).length) return;
    if (!this.snapshot || this.client.phase !== 'ready') {
      this.notice('共有設定を保存できません。接続を確認してください');
      return;
    }
    Object.assign(this.queued, changes);
    if (!this.pending) this.pump(this.generation);
  }
  private async read(generation: number): Promise<void> {
    const connection = this.client.connectionId;
    if (!connection || this.pending) return;
    this.pending = true; this.dirty = false;
    try {
      const snapshot = await this.client.getWebPreferences();
      if (generation !== this.generation) return;
      if (connection !== this.client.connectionId) throw new OperationError('stale_connection');
      this.snapshot = snapshot; this.apply(snapshot.values, Object.keys(this.queued).length > 0);this.publish();
    } catch {
      if (generation === this.generation) { this.snapshot=null;this.dirty=false;this.publish();for(const work of this.viewerQueue.splice(0))work.reject(new OperationError('unavailable'));this.notice('共有設定を読み込めませんでした'); }
    } finally {
      if (generation === this.generation) {
        this.pending = false;
        if (this.dirty && this.snapshot) void this.read(generation);
        else this.pump(generation);
      }
    }
  }
  private async flush(generation: number): Promise<void> {
    const snapshot = this.snapshot, connection = this.client.connectionId;
    if (!snapshot || !connection || this.pending) return;
    const queued = this.queued; this.queued = {};
    const set: Record<string, unknown> = {}, reset: WebField[] = [];
    for (const [key, value] of Object.entries(queued)) {
      if (!isWebField(key)) continue;
      if (value === undefined || value === null) reset.push(key); else set[key] = value;
    }
    if (!Object.keys(set).length && !reset.length) return;
    this.pending = true;
    try {
      const saved = await this.client.patchWebPreferences({ expected_revision: snapshot.revision, set, reset });
      if (generation !== this.generation || connection !== this.client.connectionId) return;
      this.snapshot = saved; this.apply(saved.values, Object.keys(this.queued).length > 0);this.publish();
    } catch {
      if (generation !== this.generation) return;
      this.queued = {}; this.snapshot = null; this.dirty = true;
      this.notice('共有設定の保存結果を確認できません。現在の設定を読み直します');
    } finally {
      if (generation === this.generation) {
        this.pending = false;
        if (this.dirty || !this.snapshot) void this.read(generation);
        else this.pump(generation);
      }
    }
  }
}
