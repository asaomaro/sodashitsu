import { workspaceOutcome, type WorkspaceEdit, type WorkspaceOutcome } from './workspace';
import { document, integer, object, packet, paneStatus, parseJSON, ProtocolError, TerminalModel, uuid,
  type Document, type PaneStatus, type Snapshot, type UUID } from './protocol';

export type Phase = 'auth_required' | 'connecting' | 'ready' | 'reconnecting' | 'protocol_error' | 'offline';
export class OperationError extends Error {
  constructor(readonly code: string) { super(code); }
}
export interface Socket {
  readyState: number;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  send(data: string): void;
  close(): void;
}
export interface Environment {
  fetch: typeof fetch;
  socket: () => Socket;
  sleep: (ms: number) => Promise<void>;
}
export interface Hooks {
  phase: (phase: Phase) => void;
  state: (state: Document) => void;
  status: (status: PaneStatus | null) => void;
  render: (snapshot: Snapshot) => Promise<void>;
  notice: (code: string) => void;
}
interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}
interface InputJob { bytes: Uint8Array; epoch: number; pane: UUID; run: UUID }
const defaultEnvironment = (): Environment => ({
  fetch: (...args) => fetch(...args),
  socket: () => new WebSocket(`${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/api/v1/ws`, 'soda.v1'),
  sleep: ms => new Promise(resolve => setTimeout(resolve, ms)),
});
/** Owns one selected subscription. All accepted mutations have an observed outcome and are never replayed. */
export class Client {
  phase: Phase = 'offline';
  state: Document | null = null;
  status: PaneStatus | null = null;
  private connection: UUID | null = null;
  private socket: Socket | null = null;
  private epoch = 0;
  private stopped = true;
  private attempt = 0;
  private id = 0;
  private pending = new Map<number, Pending>();
  private model = new TerminalModel();
  private selected: UUID | null = null;
  private subscribed: UUID | null = null;
  private draining = false;
  private selection = 0;
  private switches: Promise<void> = Promise.resolve();
  private controls: Promise<unknown> = Promise.resolve();
  private inputs: InputJob[] = [];
  private inputBytes = 0;
  private pumping = false;
  private activeInput: InputJob | null = null;
  private controlCount = 0;
  private heartbeat: ReturnType<typeof setInterval> | null = null;
  private welcomeTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly env: Environment;
  constructor(private readonly hooks: Hooks, env?: Environment) { this.env = env ?? defaultEnvironment(); }
  private phaseTo(value: Phase): void { this.phase = value; this.hooks.phase(value); }
  private setStatus(value: PaneStatus | null): void { this.status = value; this.hooks.status(value); }
  private clear(code: string): void {
    this.epoch++;
    if (this.heartbeat) clearInterval(this.heartbeat);
    if (this.welcomeTimer) clearTimeout(this.welcomeTimer);
    this.heartbeat = null; this.welcomeTimer = null;
    const socket = this.socket; this.socket = null; this.connection = null;
    if (socket) { socket.onmessage = null; socket.onclose = null; socket.onerror = null; socket.close(); }
    for (const value of this.pending.values()) { clearTimeout(value.timer); value.reject(new OperationError(code)); }
    this.pending.clear(); this.controls = Promise.resolve(); this.controlCount = 0;
    this.model.clear(); this.subscribed = null; this.draining = false;
    if (this.inputs.length) this.hooks.notice('input_discarded');
    this.inputs = []; this.inputBytes = 0;
    this.setStatus(null);
  }
  dispose(): void { this.stopped = true; this.clear('outcome_unknown'); this.phaseTo('offline'); }
  async start(): Promise<void> {
    this.stopped = false; this.attempt = 0; this.clear('outcome_unknown');
    this.phaseTo('connecting'); await this.open(this.epoch);
  }
  async login(token: string): Promise<void> {
    const result = object(await this.http('/api/v1/login', { method: 'POST', body: JSON.stringify({ token }), headers: { 'Content-Type': 'application/json' } }), ['authenticated']);
    if (result.authenticated !== true) throw new ProtocolError();
    await this.start();
  }
  async logout(): Promise<void> {
    // A failed logout must not claim that the server revoked its cookie.
    const result = object(await this.http('/api/v1/logout', { method: 'POST' }), ['authenticated']);
    if (result.authenticated !== false) throw new ProtocolError();
    this.stopped = true; this.clear('outcome_unknown'); this.state = null; this.phaseTo('auth_required');
  }
  private async http(path: string, init: RequestInit = {}): Promise<unknown> {
    const controller = new AbortController(), timer = setTimeout(() => controller.abort(), 12000);
    try {
      const response = await this.env.fetch(path, { ...init, credentials: 'same-origin', cache: 'no-store', signal: controller.signal });
      if (!response.ok) throw new OperationError(({400:'invalid_input',401:'unauthorized',403:'forbidden',404:'not_found',409:'conflict',413:'observation_limit',429:'busy'} as Record<number,string>)[response.status] ?? (init.method ? 'outcome_unknown' : 'unavailable'));
      const reader = response.body?.getReader(); if (!reader) throw new ProtocolError();
      const decoder = new TextDecoder('utf-8', { fatal: true }); let raw = '', size = 0;
      try {
        for (;;) {
          const { done, value } = await reader.read(); if (done) break;
          size += value.byteLength; if (size > 65536) throw new ProtocolError();
          raw += decoder.decode(value, { stream: true });
        }
        raw += decoder.decode();
      } finally { await reader.cancel(); }
      return parseJSON(raw, 65536);
    } catch (error) {
      if (error instanceof OperationError || error instanceof ProtocolError) throw error;
      throw new OperationError(init.method ? 'outcome_unknown' : 'unavailable');
    } finally { clearTimeout(timer); }
  }
  private async open(epoch: number): Promise<void> {
    try {
      const auth = object(await this.http('/api/v1/session'), ['authenticated']);
      if (auth.authenticated !== true) throw new ProtocolError();
      if (epoch !== this.epoch || this.stopped) return;
      const socket = this.env.socket(); this.socket = socket;
      let chain = Promise.resolve(), queuedBytes = 0, queuedFrames = 0;
      this.welcomeTimer = setTimeout(() => this.lost(epoch), 5000);
      socket.onmessage = event => {
        if (typeof event.data !== 'string') { this.protocol(new ProtocolError()); return; }
        const size = new TextEncoder().encode(event.data).length;
        queuedBytes += size; queuedFrames++;
        if (queuedBytes > 20 * 1024 * 1024 || queuedFrames > 128) { this.protocol(new ProtocolError()); return; }
        chain = chain.then(async () => {
          if (epoch !== this.epoch) return;
          if (typeof event.data !== 'string') throw new ProtocolError();
          await this.receive(event.data, epoch);
        }).catch(error => { if (epoch === this.epoch) this.protocol(error); }).finally(() => { queuedBytes -= size; queuedFrames--; });
      };
      socket.onclose = () => this.lost(epoch);
      socket.onerror = () => this.lost(epoch);
    } catch (error) {
      if (epoch !== this.epoch) return;
      if (error instanceof ProtocolError) this.protocol(error);
      else if (error instanceof OperationError && error.code === 'unauthorized') {
        this.stopped = true; this.clear('outcome_unknown'); this.state = null; this.phaseTo('auth_required');
      } else this.lost(epoch);
    }
  }
  private protocol(_error: unknown): void {
    this.stopped = true; this.clear('outcome_unknown'); this.phaseTo('protocol_error'); this.hooks.notice('protocol_error');
  }
  private lost(epoch: number): void {
    if (epoch !== this.epoch || this.stopped) return;
    this.clear('outcome_unknown');
    if (++this.attempt > 6) { this.phaseTo('offline'); return; }
    this.phaseTo('reconnecting');
    const next = this.epoch;
    void this.env.sleep(Math.min(250 * 2 ** (this.attempt - 1), 5000)).then(() => {
      if (next === this.epoch && !this.stopped) void this.open(next);
    });
  }
  private async receive(raw: string, epoch: number): Promise<void> {
    const value = packet(raw);
    if ('id' in value) {
      const pending = this.pending.get(value.id);
      if (!pending) throw new ProtocolError();
      this.pending.delete(value.id); clearTimeout(pending.timer);
      if ('error' in value) pending.reject(new OperationError(value.error.code)); else pending.resolve(value.result);
      return;
    }
    if (value.event === 'welcome') {
      if (this.connection) throw new ProtocolError();
      this.connection = value.connection_id;
      if (this.welcomeTimer) clearTimeout(this.welcomeTimer); this.welcomeTimer = null;
      // Do not await a reply from within the ordered message consumer.
      void this.control('state_read').then(result => {
        if (epoch !== this.epoch) return;
        this.publish(document(result)); this.phaseTo('ready');
        this.heartbeat = setInterval(() => { void this.control('ping').then(() => { if(epoch === this.epoch)this.attempt=0; }).catch(() => this.lost(epoch)); }, 20000);
        void this.select(this.selected).catch(error => this.report(error));
      }).catch(error => { if (epoch === this.epoch) error instanceof ProtocolError ? this.protocol(error) : this.lost(epoch); });
      return;
    }
    if (!this.connection) throw new ProtocolError();
    if (value.event === 'state_changed') { this.publish(value.state); return; }
    if (this.draining && value.pane_id === this.subscribed) return;
    const snapshot = this.model.apply(value, new TextEncoder().encode(raw).length);
    if (snapshot) {
      let timer: ReturnType<typeof setTimeout> | undefined;
      try { await Promise.race([this.hooks.render(snapshot), new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new ProtocolError()), 2500);
      })]); } finally { if (timer) clearTimeout(timer); }
      if (epoch !== this.epoch || this.draining) return;
      this.send({ id: 0, method: 'pane_ack', params: { pane_id: value.pane_id, run_id: value.run_id, sequence: value.sequence } });
      this.attempt = 0;
      if (snapshot.exit || snapshot.error) {
        const previous = this.status;
        if (previous) this.setStatus({ ...previous, status: snapshot.error ? 'failed' : 'exited', exit: snapshot.exit, error: snapshot.error });
      }
    }
  }
  private publish(value: Document): void {
    this.state = value; this.hooks.state(value);
    if (this.selected && !value.snapshot.workspaces.some(w => w.tabs.some(t => t.panes.some(p => p.id === this.selected)))) {
      void this.select(null).catch(error => this.report(error));
    }
  }
  private send(value: unknown): void {
    if (!this.socket || this.socket.readyState !== 1 || !this.connection) throw new OperationError('unavailable');
    try { this.socket.send(JSON.stringify(value)); } catch { throw new OperationError('outcome_unknown'); }
  }
  private request(method: string, params?: unknown): Promise<unknown> {
    if (this.pending.size >= 32) return Promise.reject(new OperationError('busy'));
    if (this.id === 0xffffffff) return Promise.reject(new OperationError('request_limit'));
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id); reject(new OperationError('outcome_unknown'));
        // A late reply cannot be paired safely. Renew the epoch without replay.
        this.lost(this.epoch);
      }, 5000);
      this.pending.set(id, { resolve, reject, timer });
      try { this.send({ id, method, ...(params === undefined ? {} : { params }) }); }
      catch (error) { this.pending.delete(id); clearTimeout(timer); reject(error); }
    });
  }
  private control(method: string, params?: unknown): Promise<unknown> {
    if (this.controlCount >= 32) return Promise.reject(new OperationError('busy'));
    this.controlCount++; const epoch = this.epoch;
    const result = this.controls.then(async () => {
      if (epoch !== this.epoch) throw new OperationError('stale_connection');
      await this.env.sleep(80);
      if (epoch !== this.epoch) throw new OperationError('stale_connection');
      const value = await this.request(method, params);
      const field = ({ ping: 'pong', pane_subscribe: 'subscribed', pane_unsubscribe: 'unsubscribed' } as Record<string,string>)[method];
      if (field && object(value, [field])[field] !== true) throw new ProtocolError();
      return value;
    });
    this.controls = result.catch(() => undefined); return result.catch(error => {
      if (epoch === this.epoch && error instanceof ProtocolError) this.protocol(error);
      throw error;
    }).finally(() => { if (epoch === this.epoch) this.controlCount--; });
  }
  select(pane: UUID | null): Promise<void> {
    if (pane !== null) uuid(pane);
    this.selected = pane; const selection = ++this.selection, epoch = this.epoch;
    // Stop sending immediately, even if a previous render callback is still pending.
    this.draining = true;
    if (this.inputs.length) this.hooks.notice('input_discarded');
    this.inputs = []; this.inputBytes = this.activeInput?.epoch === this.epoch ? this.activeInput.bytes.length : 0; this.setStatus(null);
    const result = this.switches.catch(() => undefined).then(async () => {
      if (selection !== this.selection || epoch !== this.epoch || this.phase !== 'ready') return;
      if (this.subscribed) await this.control('pane_unsubscribe', { pane_id: this.subscribed });
      if (selection !== this.selection || epoch !== this.epoch) return;
      this.subscribed = null; this.model.clear();
      if (pane === null) { this.draining = false; return; }
      const status = paneStatus(await this.http(`/api/v1/panes/${pane}/status`));
      if (status.pane_id !== pane) throw new ProtocolError();
      if (selection !== this.selection || epoch !== this.epoch) return;
      this.setStatus(status);
      if (!status.run_id) { this.attempt = 0; this.draining = false; return; }
      this.model.expect(pane, status.run_id); this.subscribed = pane; this.draining = false;
      try { await this.control('pane_subscribe', { pane_id: pane, run_id: status.run_id }); }
      catch (error) { if (epoch === this.epoch && selection === this.selection) { this.subscribed = null; this.model.clear(); this.setStatus(null); } throw error; }
    });
    this.switches = result;
    return result.catch(error => { if (error instanceof ProtocolError && epoch === this.epoch) this.protocol(error); throw error; });
  }
  /** Copy caller bytes now. A rejection discards the whole unsent batch, never silently truncates a paste. */
  input(bytes: Uint8Array): void {
    const status = this.status;
    if (this.phase !== 'ready' || this.draining || status?.status !== 'running' || !status.run_id) throw new OperationError('not_running');
    if (!bytes.length) return;
    const tail = this.inputs.at(-1);
    const space = tail && tail.epoch === this.epoch && tail.pane === status.pane_id && tail.run === status.run_id ? 8192 - tail.bytes.length : 0;
    const jobs = Math.ceil(Math.max(0, bytes.length - space) / 8192);
    if (bytes.length + this.inputBytes > 65536 || jobs + this.inputs.length + (this.activeInput?.epoch === this.epoch ? 1 : 0) > 32) throw new OperationError('input_limit');
    const joined = Math.min(space, bytes.length);
    if (tail && joined) { const combined = new Uint8Array(tail.bytes.length + joined); combined.set(tail.bytes); combined.set(bytes.subarray(0, joined), tail.bytes.length); tail.bytes = combined; }
    for (let i = joined; i < bytes.length; i += 8192) this.inputs.push({ bytes: bytes.slice(i, i + 8192), epoch: this.epoch, pane: status.pane_id, run: status.run_id });
    this.inputBytes += bytes.length;
    if (!this.pumping) void this.pump();
  }
  private async pump(): Promise<void> {
    this.pumping = true;
    try {
      while (this.inputs.length) {
        const job = this.inputs.shift()!; this.activeInput = job;
        try {
          if (job.epoch !== this.epoch || job.pane !== this.selected || job.run !== this.status?.run_id || this.draining) throw new OperationError('input_discarded');
          let binary = ''; for (const byte of job.bytes) binary += String.fromCharCode(byte);
          const data_base64 = btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
          const reply = object(await this.request('pane_input', { pane_id: job.pane, run_id: job.run, data_base64 }), ['accepted_bytes']);
          if (integer(reply.accepted_bytes, 1, 8192) !== job.bytes.length) throw new ProtocolError();
          // 240/s native allowance; avoid consuming it with key repeat plus small IME chunks.
          await this.env.sleep(5);
        } catch (error) {
          if (job.epoch === this.epoch) this.report(error);
          if (job.epoch === this.epoch) { this.inputs = []; this.inputBytes = job.bytes.length; }
          if (job.epoch === this.epoch && error instanceof ProtocolError) this.protocol(error);
          break;
        } finally { if (job.epoch === this.epoch) this.inputBytes -= job.bytes.length; this.activeInput = null; }
      }
    } finally { this.pumping = false; if (this.inputs.length) void this.pump(); }
  }
  report(error: unknown): void { this.hooks.notice(error instanceof OperationError ? error.code : 'protocol_error'); }
  private requireReady(): void { if (this.phase !== 'ready' || !this.connection) throw new OperationError('unavailable'); }
  async refreshState(): Promise<void> {
    this.requireReady(); const epoch = this.epoch;
    const value = document(await this.control('state_read'));
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('outcome_unknown');
    this.publish(value);
  }
  async edit(edit: WorkspaceEdit): Promise<WorkspaceOutcome> {
    this.requireReady();
    const epoch = this.epoch, body = JSON.stringify(edit);
    if (new TextEncoder().encode(body).length > 8192) throw new OperationError('invalid_input');
    const result = await this.http('/api/v1/workspace-operations', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body,
    });
    // The accepted server job may have completed, but this UI context was renewed.
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('outcome_unknown');
    return workspaceOutcome(edit, result);
  }
  async create(cwd: string, shell: string): Promise<{ workspace_id: UUID; tab_id: UUID; pane_id: UUID }> {
    this.requireReady();
    const result = object(await this.http('/api/v1/workspaces', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cwd, shell }) }), ['workspace_id','tab_id','pane_id']);
    return { workspace_id: uuid(result.workspace_id), tab_id: uuid(result.tab_id), pane_id: uuid(result.pane_id) };
  }
  async remove(workspace: UUID): Promise<void> {
    this.requireReady(); uuid(workspace);
    const result = object(await this.http(`/api/v1/workspaces/${workspace}`, { method: 'DELETE' }), ['removed']);
    if (result.removed !== true) throw new ProtocolError();
  }
  async startPane(pane: UUID): Promise<void> {
    this.requireReady(); uuid(pane);
    const result = object(await this.http(`/api/v1/panes/${pane}/start`, { method: 'POST' }), ['started']);
    if (result.started !== true) throw new ProtocolError();
    if (this.selected === pane) await this.select(pane);
  }
  private fence(): { path: string; headers: Record<string,string>; epoch: number } {
    this.requireReady(); const status = this.status;
    if (this.draining || !status?.run_id || status.status !== 'running' || !this.connection) throw new OperationError('not_running');
    return { path: `/api/v1/panes/${status.pane_id}`, headers: { 'Soda-Connection-Id': this.connection, 'Soda-Run-Id': status.run_id }, epoch: this.epoch };
  }
  async stopPane(): Promise<void> {
    const fence = this.fence(), pane = this.selected;
    const result = object(await this.http(`${fence.path}/stop`, { method: 'POST', headers: fence.headers }), ['stopped','exit']);
    if (result.stopped !== true) throw new ProtocolError();
    if (fence.epoch === this.epoch && pane === this.selected) await this.select(pane);
  }
  async resize(cols: number, rows: number, pixel_width: number, pixel_height: number): Promise<void> {
    const fence = this.fence();
    for (const value of [cols,rows,pixel_width,pixel_height]) integer(value, 0, 65535);
    const result = object(await this.http(`${fence.path}/resize`, { method: 'POST', headers: { ...fence.headers, 'Content-Type': 'application/json' }, body: JSON.stringify({ cols,rows,pixel_width,pixel_height }) }), ['resized']);
    if (result.resized !== true) throw new ProtocolError();
  }
}
