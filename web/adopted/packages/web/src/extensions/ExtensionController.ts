import type { PackageCandidate, PackageReceipt, PackageTarget } from '../../../../../src/extension-packages';
import { OperationError, type Client } from '../../../../../src/client';
import type { ApprovalRecord, Candidate, Change, OperationRecord } from '../../../../../src/extensions';
import { isTerminal } from '../../../../../src/extensions';
import type { useExtensionsStore } from '../store/extensions.js';
import { projectCatalog, type NativeExtensionInfo } from './nativeExtension.js';
import { failedToastText, newlyFailed } from './extensionView.js';

export type ReloadResult = 'ok' | 'failed' | 'unknown' | 'skipped';
export type OpResult = 'done' | 'failed' | 'unknown' | 'skipped';
export type ApprovalResult = OpResult | 'stale';
export interface ExtensionControllerOptions {
  client: Client;
  active?: () => boolean;
  store: ReturnType<typeof useExtensionsStore>;
  toast(message: string): void;
}
interface Job {
  id: string;
  key: string;
  digest: string;
  intent: Change | { kind: 'package_install' | 'package_enable'; target: PackageTarget | {scope:'project'} };
  sent: boolean;
  record: OperationRecord | PackageReceipt | null;
  timer: ReturnType<typeof setTimeout> | null;
  deadline: number;
  unknown: boolean;
  polling: object | null;
  resolve(result: ApprovalResult): void;
}

export class ExtensionController {
  private generation = 0;
  private sessionGeneration = 0;
  private connected = false;
  private inFlight = false;
  private again = false;
  private prev: NativeExtensionInfo[] | null = null;
  private jobs = new Map<string, Job>();
  private demand = new Set<string>();
  private refreshTimer: ReturnType<typeof setTimeout> | null = null;
  private retry = 0;

  constructor(private readonly opts: ExtensionControllerOptions) {}

  onOpened(): void {
    this.connected = true;
    this.generation++;
    this.retry = 0;
    void this.refresh();
    for (const job of this.jobs.values()) if (!job.unknown) void this.poll(job);
    if (this.demand.has('history') && this.demand.has('settings')) void this.loadApprovals();
  }
  onClosed(): void {
    this.connected = false;
    this.generation++;
    this.inFlight = false;
    this.again = false;
    this.prev = null;
    if (this.refreshTimer) clearTimeout(this.refreshTimer);
    this.refreshTimer = null;
    for (const job of this.jobs.values()) {
      if (job.timer) clearTimeout(job.timer);
      job.timer = null;
      job.polling = null;
    }
    this.opts.store.clear();
    for (const job of this.jobs.values()) {
      if (job.unknown) this.opts.store.setUnknown(job.key, job.id);
      else this.opts.store.setBusy(job.key, true);
    }
  }
  /** Pause root-owned receipts across visible realm changes; never replay them. */
  resetForMachineSwitch(): void { this.onClosed(); }
  resetForSession(): void {
    this.sessionGeneration++;
    this.onClosed();
    for (const job of this.jobs.values()) {
      job.resolve('skipped');
      this.opts.store.setUnknown(job.key, null);
    }
    this.jobs.clear();
    this.opts.store.busy = new Set();
    this.opts.store.operationUnknown = new Map();
    this.opts.store.operationResults = new Map();
    this.opts.store.dismissedPending = new Set();
  }
  setDemand(key: string, on: boolean): void {
    if (on) this.demand.add(key);
    else this.demand.delete(key);
    if (this.refreshTimer) { clearTimeout(this.refreshTimer); this.refreshTimer = null; }
    if (on && this.connected) void this.refresh();
    else this.scheduleRefresh(this.demand.size ? 2000 : 5000);
  }
  private scheduleRefresh(delay: number): void {
    if (!this.connected || this.opts.active?.() === false || this.refreshTimer) return;
    this.refreshTimer = setTimeout(() => { this.refreshTimer = null; void this.refresh(); }, delay);
  }
  onChanged(): void { void this.refresh(); }

  async refresh(): Promise<void> {
    if (!this.connected || this.opts.active?.() === false) return;
    if (this.inFlight) { this.again = true; return; }
    this.inFlight = true;
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    try {
      const catalog = await this.opts.client.extensions();
      if (g !== this.generation || !owner() || this.opts.active?.() === false) return;
      if (!catalog.ready) {
        this.opts.store.setLoadFailed();
        this.scheduleRefresh([1000, 3000, 8000][this.retry++] ?? (this.demand.size ? 2000 : 5000));
        return;
      }
      const rows = projectCatalog(catalog);
      for (const e of newlyFailed(this.prev, rows.extensions)) this.opts.toast(failedToastText(e.id));
      this.prev = rows.extensions;
      this.retry = 0;
      this.opts.store.setList(rows);
      this.scheduleRefresh(this.demand.size ? 2000 : 5000);
    } catch {
      if (g === this.generation) {
        this.opts.store.setLoadFailed();
        this.scheduleRefresh([1000, 3000, 8000][this.retry++] ?? (this.demand.size ? 2000 : 5000));
      }
    } finally {
      if (g === this.generation) {
        this.inFlight = false;
        if (this.again) { this.again = false; void this.refresh(); }
      }
    }
  }

  async reload(quiet = false, current: () => boolean = () => true): Promise<ReloadResult> {
    const g = this.generation, session = this.sessionGeneration, owner = this.opts.client.localManagementConnection();
    try {
      await this.opts.client.reloadExtensions(() => g === this.generation && owner() && this.opts.active?.() !== false && current());
      if (g !== this.generation || !owner()) return 'skipped';
      await this.refresh();
      return 'ok';
    } catch (error) {
      if (session !== this.sessionGeneration) return 'skipped';
      if (error instanceof OperationError && error.code === 'outcome_unknown') {
        this.opts.toast('読み直しの結果を確認できません。実行された可能性があります');
        return 'unknown';
      }
      if (g !== this.generation || !owner()) return 'skipped';
      if (!quiet) this.opts.toast('拡張の設定を読み直せませんでした');
      return 'failed';
    }
  }
  async restart(key: string, current: () => boolean = () => true): Promise<OpResult> {
    if (this.opts.store.busy.has(key)) return 'skipped';
    const g = this.generation, session = this.sessionGeneration, owner = this.opts.client.localManagementConnection();
    this.opts.store.setBusy(key, true);
    try {
      await this.opts.client.restartExtension(key, () => g === this.generation && owner() && this.opts.active?.() !== false && current());
      return g === this.generation ? 'done' : 'skipped';
    } catch (error) {
      if (session !== this.sessionGeneration) return 'skipped';
      if (error instanceof OperationError && error.code === 'outcome_unknown') {
        this.opts.toast('起動し直しの結果を確認できません。実行された可能性があります');
        return 'unknown';
      }
      if (g === this.generation) this.opts.toast('拡張を起動し直せませんでした');
      return 'failed';
    } finally {
      if (g === this.generation) { this.opts.store.setBusy(key, false); void this.refresh(); }
    }
  }
  async candidate(key: string, current: () => boolean): Promise<Candidate | null> {
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    try {
      const result = await this.opts.client.extensionCandidate(key);
      return g === this.generation && owner() && this.opts.active?.() !== false && current() ? result : null;
    } catch {
      if (g === this.generation && owner() && current()) this.opts.toast('拡張の詳細を取得できませんでした');
      return null;
    }
  }
  async log(key: string): Promise<{ lines: string[]; dropped: number } | null> {
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    try {
      const result = await this.opts.client.extensionLog(key);
      return g === this.generation && owner() ? result : null;
    } catch {
      if (g === this.generation) this.opts.toast('拡張のログを読めませんでした');
      return null;
    }
  }
  async loadApprovals(): Promise<void> {
    if (!this.demand.has('settings')) return;
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    try {
      const result = await this.opts.client.extensionApprovals();
      if (g === this.generation && owner() && this.opts.active?.() !== false && this.demand.has('settings')) this.opts.store.approvalHistory = result;
    } catch {
      if (g === this.generation && this.demand.has('settings')) this.opts.toast('承認の記録を取得できませんでした');
    }
  }
  async setEnabled(key: string, enabled: boolean, current: () => boolean = () => true): Promise<ApprovalResult> {
    const row = this.opts.store.list?.extensions.find(e => e.key === key);
    return row ? this.submit(key, row.digest, { kind: 'enabled', enabled },
      () => current() && this.opts.store.list?.extensions.some(e => e.key === key && e.digest === row.digest) === true) : 'skipped';
  }
  async approve(key: string, digest: string, current: () => boolean = () => true): Promise<ApprovalResult> {
    return this.submit(key, digest, { kind: 'approve' }, current);
  }
  async deny(key: string, digest: string, current: () => boolean = () => true): Promise<ApprovalResult> {
    return this.submit(key, digest, { kind: 'deny' }, current);
  }
  async revoke(key: string, digest: string, current: () => boolean = () => true): Promise<ApprovalResult> {
    return this.submit(key, digest, { kind: 'revoke' },
      () => current() && this.opts.store.list?.extensions.some(e => e.key === key && e.digest === digest) === true);
  }
  async revokeRecord(record: ApprovalRecord, current: () => boolean = () => true): Promise<ApprovalResult> {
    return this.submit(record.key, record.record_fingerprint, { kind: 'revoke_record' },
      () => current() && this.opts.store.approvalHistory?.records.some(r => r.key === record.key && r.record_fingerprint === record.record_fingerprint) === true);
  }
  async retryOperation(key: string, current: () => boolean = () => true): Promise<void> {
    const job = this.jobs.get(key);
    if (!job || !job.unknown || !this.connected || this.opts.active?.() === false || !this.opts.client.localManagementConnection()() || !current()) return;
    job.unknown = false;
    job.deadline = Date.now() + 30000;
    this.opts.store.setUnknown(key, null);
    this.opts.store.setBusy(key, true);
    void this.poll(job);
  }
  async packages(current: () => boolean): Promise<{candidates:PackageCandidate[];limited:boolean}|null> {
    const g=this.generation, owner=this.opts.client.localManagementConnection();
    try {
      const result=await this.opts.client.packageCandidates();
      return g===this.generation && owner() && this.opts.active?.()!==false && current() ? result : null;
    } catch {
      if(g===this.generation && owner() && current()) this.opts.toast('パッケージを取得できませんでした');
      return null;
    }
  }
  async installPackage(candidate: PackageCandidate, current: () => boolean): Promise<ApprovalResult> {
    return this.submitPackage(candidate.key,candidate.digest,'package_install',candidate.target,current);
  }
  async submitPackage(key:string, digest:string, kind:'package_install'|'package_enable', target:PackageTarget | {scope:'project'}, current:()=>boolean):Promise<ApprovalResult> {
    if(this.jobs.has(key)||this.jobs.size>=32||!this.connected||this.opts.active?.()===false)return 'skipped';
    const g=this.generation,owner=this.opts.client.localManagementConnection();
    let resolve!:(value:ApprovalResult)=>void;
    const settled=new Promise<ApprovalResult>(yes=>{resolve=yes;});
    const job:Job={id:crypto.randomUUID(),key,digest,intent:{kind,target},sent:false,record:null,timer:null,deadline:Date.now()+300000,unknown:false,polling:null,resolve};
    this.jobs.set(key,job);this.opts.store.setBusy(key,true);
    try {
      const record=await this.opts.client.changePackage(job.id,key,digest,kind,target,
        ()=>g===this.generation&&owner()&&this.opts.active?.()!==false&&current(),()=>{job.sent=true;});
      if(this.jobs.get(key)!==job)return 'skipped';
      job.record=record;
      job.intent={kind,target:record.change.target};
      if(!['queued','running','uncertain'].includes(record.status))this.finish(job,this.outcome(record));
      else void this.poll(job);
    } catch {
      if(this.jobs.get(key)!==job)return 'skipped';
      if(job.sent)void this.poll(job);
      else if(g!==this.generation||!owner()||this.opts.active?.()===false||!current())this.finish(job,'skipped');
      else this.finish(job,'failed');
    }
    return settled;
  }
  private async submit(key: string, digest: string, intent: Change, current: () => boolean): Promise<ApprovalResult> {
    if (this.jobs.has(key) || this.jobs.size >= 32 || !this.connected || this.opts.active?.() === false) return 'skipped';
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    let resolve!: (value: ApprovalResult) => void;
    const settled = new Promise<ApprovalResult>(yes => { resolve = yes; });
    const job: Job = { id: crypto.randomUUID(), key, digest, intent, sent: false, record: null,
      timer: null, deadline: Date.now() + 300000, unknown: false, polling: null, resolve };
    this.jobs.set(key, job);
    this.opts.store.setBusy(key, true);
    try {
      const record = await this.opts.client.changeExtension(job.id, { key, digest }, intent,
        () => g === this.generation && owner() && this.opts.active?.() !== false && current(), () => { job.sent = true; });
      if (this.jobs.get(key) !== job) return 'skipped';
      job.record = record;
      if (isTerminal(record)) this.finish(job, this.outcome(record));
      else void this.poll(job);
    } catch {
      if (this.jobs.get(key) !== job) return 'skipped';
      if (job.sent) void this.poll(job);
      else if (g !== this.generation || !owner() || this.opts.active?.() === false || !current()) this.finish(job, 'skipped');
      else this.finish(job, 'failed');
    }
    return settled;
  }
  private outcome(record: OperationRecord | PackageReceipt): ApprovalResult {
    return record.status === 'succeeded' ? 'done' :
      record.error === 'approval_changed' || record.error === 'conflict' ? 'stale' : 'failed';
  }
  private unknown(job: Job): void {
    if (this.jobs.get(job.key) !== job) return;
    job.unknown = true;
    if (job.timer) clearTimeout(job.timer);
    job.timer = null;
    this.opts.store.setBusy(job.key, false);
    this.opts.store.setUnknown(job.key, job.id);
    job.resolve('skipped');
    this.opts.toast('変更の結果を確認できません。操作IDで再確認してください');
  }
  private async poll(job: Job): Promise<void> {
    if (!this.connected || this.opts.active?.() === false || job.unknown || job.polling || this.jobs.get(job.key) !== job) return;
    if (Date.now() >= job.deadline) { this.unknown(job); return; }
    const g = this.generation, owner = this.opts.client.localManagementConnection();
    const token = job.polling = {};
    try {
      const record = job.intent.kind === 'package_install' || job.intent.kind === 'package_enable'
        ? await this.opts.client.packageOperation(job.id) : await this.opts.client.extensionOperation(job.id);
      if (g !== this.generation || !owner() || this.opts.active?.() === false || this.jobs.get(job.key) !== job) return;
      if (record.key !== job.key || record.digest !== job.digest || record.change.kind !== job.intent.kind ||
          (('target' in job.intent) && ('target' in record.change) &&
           (record.change.target.scope !== job.intent.target.scope || ('workspace_id' in job.intent.target && JSON.stringify(record.change.target) !== JSON.stringify(job.intent.target)))) ||
          (!('target' in job.intent) && JSON.stringify(record.change) !== JSON.stringify(job.intent))) {
        this.unknown(job); return;
      }
      job.record = record;
      if ('target' in record.change) job.intent = record.change;
      if (!['queued', 'running', 'uncertain'].includes(record.status)) { this.finish(job, this.outcome(record)); return; }
    } catch (error) {
      if (g !== this.generation || !owner() || this.opts.active?.() === false || this.jobs.get(job.key) !== job) return;
      if (error instanceof OperationError && ['not_found', 'authentication_required', 'invalid_request'].includes(error.code)) {
        this.unknown(job); return;
      }
    } finally {
      if (job.polling === token) job.polling = null;
    }
    if (g === this.generation && owner() && this.opts.active?.() !== false && !job.unknown && this.jobs.get(job.key) === job)
      job.timer = setTimeout(() => { job.timer = null; void this.poll(job); }, 1000);
  }
  private finish(job: Job, result: ApprovalResult): void {
    if (this.jobs.get(job.key) !== job) return;
    if (job.timer) clearTimeout(job.timer);
    this.jobs.delete(job.key);
    if (job.record) this.opts.store.setResult(job.record);
    if (result === 'stale') this.opts.toast('拡張の登録または承認記録が変わりました。確認し直してください');
    else if (result === 'failed') this.opts.toast(job.record
      ? '拡張の変更を完了できませんでした。保存結果を確認してください'
      : '拡張の変更を送信できませんでした');
    this.opts.store.setBusy(job.key, false);
    this.opts.store.setUnknown(job.key, null);
    job.resolve(result);
    void this.refresh();
    if (this.opts.store.approvalHistory) void this.loadApprovals();
  }
}
