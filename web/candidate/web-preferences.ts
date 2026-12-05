import type { Client } from '../src/client';
import { isWebField, type WebField, type WebPreferences, type WebValues } from '../src/web-preferences';

/** One in-flight save; notifications cause a read after it settles, never an automatic replay. */
export class WebPreferencesController {
  private generation = 0;
  private snapshot: WebPreferences | null = null;
  private pending = false;
  private dirty = false;
  private queued: WebValues = {};
  constructor(private readonly client: Client, private readonly apply: (values: WebValues, preview: boolean) => void,
    private readonly notice: (message: string) => void) {}

  open(): void { this.generation++; this.snapshot = null; this.pending = false; this.dirty = false; this.queued = {}; void this.read(this.generation); }
  close(): void {
    this.generation++;
    if (this.pending) this.notice('設定の保存結果を確認できません。再接続後に現在値を確認してください');
    this.snapshot = null; this.pending = false; this.dirty = false; this.queued = {};
  }
  changed(): void {
    this.dirty = true;
    if (!this.pending && this.snapshot) void this.read(this.generation);
  }
  write(patch: Record<string, unknown>): void {
    const changes = Object.fromEntries(Object.entries(patch).filter(([key]) => isWebField(key))) as WebValues;
    if (!Object.keys(changes).length) return;
    if (!this.snapshot || this.client.phase !== 'ready') {
      this.notice('共有設定を保存できません。接続を確認してください');
      return;
    }
    Object.assign(this.queued, changes);
    if (!this.pending) void this.flush(this.generation);
  }
  private async read(generation: number): Promise<void> {
    const connection = this.client.connectionId;
    if (!connection || this.pending) return;
    this.pending = true; this.dirty = false;
    try {
      const snapshot = await this.client.getWebPreferences();
      if (generation !== this.generation || connection !== this.client.connectionId) return;
      this.snapshot = snapshot; this.apply(snapshot.values, Object.keys(this.queued).length > 0);
    } catch {
      if (generation === this.generation) this.notice('共有設定を読み込めませんでした');
    } finally {
      if (generation === this.generation) {
        this.pending = false;
        if (Object.keys(this.queued).length && this.snapshot) void this.flush(generation);
        else if (this.dirty && this.snapshot) void this.read(generation);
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
      this.snapshot = saved; this.apply(saved.values, Object.keys(this.queued).length > 0);
    } catch {
      if (generation !== this.generation) return;
      this.queued = {}; this.snapshot = null; this.dirty = true;
      this.notice('共有設定の保存結果を確認できません。現在の設定を読み直します');
    } finally {
      if (generation === this.generation) {
        this.pending = false;
        if (this.dirty || !this.snapshot) void this.read(generation);
        else if (Object.keys(this.queued).length) void this.flush(generation);
      }
    }
  }
}
