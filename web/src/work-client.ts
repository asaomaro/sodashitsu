/** One actually owned HTTP observation; current UI intent never authorizes IO. */
import {projectDirectory} from './apps';
import {OperationError, type Phase} from './client';
import {ProtocolError, uuid, type UUID, type Workspace} from './protocol';
import {workCatalogue, workKind, workResource, verifiedWorkRead, type WorkCatalogue, type WorkKind, type WorkRead, type WorkRule, type WorkSkill} from './work-inspection';

export interface WorkTransport {
  readonly phase: Phase; readonly workGeneration: number;
  workInspect(workspace: UUID, kind: WorkKind, cancelled?: Promise<void>): Promise<WorkCatalogue>;
  workRead(catalogue: UUID, item: UUID, path: string | null, cancelled?: Promise<void>): Promise<WorkRead>;
}
export interface WorkContext { readonly workspace: UUID; readonly project: string | null }
type Item = WorkRule | WorkSkill;
type Intent = {kind: 'inspect'} | {kind: 'read'; catalogue: WorkCatalogue; item: Item; path: string | null};
interface Reading { generation: number; revision: number; epoch: number; context: WorkContext; kind: WorkKind; intent: Intent; cancel: () => void; cancelled: Promise<void> }
const codes = new Set(['work_invalid','work_not_found','work_unsupported','work_changed','work_stale','work_busy','work_cancelled','work_io','work_internal','work_timeout','unauthorized','forbidden','observation_limit','unavailable','stale_connection','method_not_allowed','deadline']);
const CATALOGUE_TTL_MS = 15 * 60 * 1000; // crates/work-inspection/src/limits.rs
function safe(error: unknown): string {
  return error instanceof ProtocolError ? 'protocol_error' : error instanceof OperationError && codes.has(error.code) ? error.code : 'unavailable';
}
export class WorkClient {
  #context: WorkContext | null = null; #visible = false; #ready = false; #epoch = -1;
  #generation = 0; #revision = 0; #kind: WorkKind = 'codex'; #stale = false; #disposed = false;
  #catalogue: WorkCatalogue | null = null; #item: Item | null = null; #document: WorkRead | null = null; #problem: string | null = null;
  #intent: Intent | null = null; #reading: Reading | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #started = 0; #deadline = 0;
  readonly #jobs = new Set<Promise<void>>(); #disposal: Promise<void> | null = null;
  constructor(readonly transport: WorkTransport, readonly changed: () => void = () => {}, readonly now: () => number = Date.now,
    readonly remoteClock = false) {}
  get context(): WorkContext | null { return this.#context; }
  get kind(): WorkKind { return this.#kind; }
  get catalogue(): WorkCatalogue | null { return this.#catalogue; }
  get item(): Item | null { return this.#item; }
  get document(): WorkRead | null { return this.#document; }
  get problem(): string | null { return this.#problem; }
  get stale(): boolean { return this.#stale; }
  get generation(): number { return this.#generation; }
  get available(): boolean { return !this.#disposed && this.#visible && this.#ready && this.transport.phase === 'ready' && this.transport.workGeneration === this.#epoch && this.#context?.project != null; }
  get waiting(): boolean { return this.available && (this.#intent !== null || this.#reading !== null && this.#current(this.#reading)); }
  get canRead(): boolean { return this.available && !this.#stale && this.#catalogue !== null && this.#remaining() > 0; }
  #remaining(): number {
    const now = this.now();
    return Number.isSafeInteger(now) && (!this.remoteClock || now >= this.#started) ? this.#deadline - now : 0;
  }
  #current(read: Reading): boolean {
    return this.available && this.#reading === read && read.generation === this.#generation && read.revision === this.#revision
      && read.epoch === this.transport.workGeneration && read.context === this.#context && read.kind === this.#kind;
  }
  #clear(): void {
    this.#catalogue = null; this.#item = null; this.#document = null; this.#problem = null;
    this.#started = 0; this.#deadline = 0;
    if (this.#timer !== null) clearTimeout(this.#timer); this.#timer = null;
  }
  #invalidate(stale: boolean): void {
    this.#generation++; this.#revision++; this.#reading?.cancel(); this.#intent = null; this.#clear(); this.#stale = stale;
  }
  /** Visibility/selected workspace/connection changes; a changed PJ never auto-loads. */
  view(input: Pick<Workspace, 'id' | 'project_dir'> | null, visible: boolean): void {
    if (this.#disposed) return; if (typeof visible !== 'boolean') throw new ProtocolError();
    const context = input === null ? null : {workspace: uuid(input.id), project: projectDirectory(input.project_dir)};
    this.#view(context, visible);
  }
  #view(context: WorkContext | null, visible: boolean): void {
    const epoch = this.transport.workGeneration, ready = this.transport.phase === 'ready';
    if (context?.workspace === this.#context?.workspace && context?.project === this.#context?.project && visible === this.#visible && epoch === this.#epoch && ready === this.#ready) return;
    const opening = visible && !this.#visible;
    this.#invalidate(visible && !opening); this.#context = context === null ? null : Object.freeze(context);
    this.#visible = visible; this.#epoch = epoch; this.#ready = ready;
    if (opening && this.available) this.#intent = {kind: 'inspect'};
    this.changed(); this.#pump();
  }
  /** Must receive every publication before Vue can coalesce a project ABA. */
  observe(workspaces: readonly Pick<Workspace, 'id' | 'project_dir'>[]): void {
    if (this.#disposed || this.#context === null) return;
    const current = workspaces.find(w => w.id === this.#context!.workspace);
    this.#view(current ? {workspace: uuid(current.id), project: projectDirectory(current.project_dir)} : null, this.#visible);
  }
  selectKind(value: WorkKind): void {
    if (this.#disposed) return; const kind = workKind(value); if (kind === this.#kind) return;
    this.#kind = kind; this.#invalidate(!this.available);
    if (this.available) this.#intent = {kind: 'inspect'};
    this.changed(); this.#pump();
  }
  refresh(): void {
    if (!this.available) throw new OperationError('unavailable');
    this.#invalidate(false); this.#intent = {kind: 'inspect'}; this.changed(); this.#pump();
  }
  read(id: UUID, path: string | null = null): void {
    if (!this.canRead) throw new OperationError('work_stale');
    const key = uuid(id), resource = workResource(path), catalogue = this.#catalogue!;
    const skill = catalogue.skills.find(s => s.id === key);
    const item = skill ?? catalogue.rules.find(r => r.id === key);
    if (!item || resource !== null && !skill) throw new ProtocolError();
    this.#revision++; this.#document = null; this.#problem = null; this.#item = item;
    this.#reading?.cancel(); this.#intent = {kind: 'read', catalogue, item, path: resource}; this.changed(); this.#pump();
  }
  back(): void {
    if (this.#disposed) return;
    this.#revision++; this.#reading?.cancel(); this.#intent = null; this.#item = null; this.#document = null; this.#problem = null; this.changed();
  }
  #expire(): void {
    if (!this.#catalogue || this.#disposed) return;
    const remaining = this.#remaining();
    if (remaining <= 0) { this.#invalidate(true); this.#problem = 'work_not_found'; this.changed(); return; }
    this.#timer = setTimeout(() => { this.#timer = null; this.#expire(); }, Math.min(remaining, 2147483647));
  }
  #pump(): void {
    if (!this.available || this.#reading !== null || this.#intent === null) return;
    let cancel!: () => void; const cancelled = new Promise<void>(resolve => { cancel = resolve; });
    const read: Reading = {generation: this.#generation, revision: this.#revision, epoch: this.#epoch, context: this.#context!, kind: this.#kind, intent: this.#intent, cancel, cancelled};
    this.#intent = null; this.#reading = read;
    const job = Promise.resolve().then(async () => {
      try {
        if (!this.#current(read)) return;
        if (read.intent.kind === 'inspect') {
          const started = this.now();
          if (!Number.isSafeInteger(started) || started < 0 || started > Number.MAX_SAFE_INTEGER - CATALOGUE_TTL_MS) throw new ProtocolError();
          const raw = await this.transport.workInspect(read.context.workspace, read.kind, read.cancelled);
          if (!this.#current(read)) return;
          const catalogue = workCatalogue(raw);
          if (catalogue.workspace_id !== read.context.workspace || catalogue.kind !== read.kind) throw new ProtocolError();
          this.#started = started;
          this.#deadline = this.remoteClock ? started + CATALOGUE_TTL_MS : catalogue.expires_at;
          if (this.#remaining() <= 0) throw new OperationError('work_not_found');
          this.#catalogue = catalogue; this.#stale = false; this.#expire();
        } else {
          const intent = read.intent;
          const raw = await this.transport.workRead(intent.catalogue.catalogue_id, intent.item.id, intent.path, read.cancelled);
          if (!this.#current(read)) return;
          const result = await verifiedWorkRead(raw);
          if (!this.#current(read)) return;
          if (intent.catalogue !== this.#catalogue || this.#remaining() <= 0) throw new OperationError('work_not_found');
          if (result.catalogue_id !== intent.catalogue.catalogue_id || result.item_id !== intent.item.id || result.path !== intent.path
            || intent.path === null && result.version !== intent.item.version) throw new ProtocolError();
          this.#document = result;
        }
      } catch (error) {
        if (this.#current(read)) {
          this.#document = null; this.#problem = safe(error);
          if (['work_changed', 'work_stale', 'work_not_found', 'stale_connection', 'unauthorized'].includes(this.#problem)) {
            const problem = this.#problem; this.#invalidate(true); this.#problem = problem;
          }
        }
      } finally {
        if (this.#reading === read) this.#reading = null;
        this.#jobs.delete(job); if (!this.#disposed) { this.changed(); this.#pump(); }
      }
    });
    this.#jobs.add(job); this.changed();
  }
  /** Cancel local observation while retaining the actual promise until settled. */
  dispose(): Promise<void> {
    if (this.#disposal) return this.#disposal;
    this.#disposed = true; this.#invalidate(false); this.#visible = false;
    this.#disposal = Promise.allSettled([...this.#jobs]).then(() => {}); return this.#disposal;
  }
}
