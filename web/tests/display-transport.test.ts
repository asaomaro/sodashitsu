import { afterEach, describe, expect, it, vi } from 'vitest';
import { Client, OperationError, type Hooks, type Socket } from '../src/client';
import { ProtocolError } from '../src/protocol';
import { C, P, R, domain } from './fixtures';
import type { DisplayPacket } from '../src/displays';
import { DisplayClient, type DisplayRenderer } from '../src/display-client';

// Standalone transport contracts, not a substitute for real server grants in parent E2E.
const S = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', I = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb';
const target = { pane_id: P, id: I, version: R };
const caps = { panel: true, band: true, actions: true, script_html: true, collapse: true };
const metadata = { event: 'displays_changed', subscription: S, message_id: I, epoch: R, displays: [] };
interface Sent { id: number; method: string; params?: Record<string, unknown> }
class FakeSocket implements Socket {
  readyState = 1; onmessage: Socket['onmessage'] = null; onclose: Socket['onclose'] = null; onerror: Socket['onerror'] = null;
  sent: Sent[] = []; handler: (value: Sent) => void = () => {};
  send(raw: string) { const value = JSON.parse(raw) as Sent; this.sent.push(value); this.handler(value); }
  close() { this.readyState = 3; }
  frame(value: unknown) { this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(value) })); }
}
const tick = async () => { for (let i = 0; i < 70; i++) await Promise.resolve(); };
const clients: Client[] = [];
afterEach(() => { for (const c of clients.splice(0)) c.dispose(); vi.useRealTimers(); });
function deferred<T>() { let resolve!: (value: T) => void; const promise = new Promise<T>(r => { resolve = r; }); return { promise, resolve }; }
function fixture() {
  const sockets: FakeSocket[] = [], fetches: { path: string; init?: RequestInit }[] = [], received: DisplayPacket[] = []; let resets = 0;
  let http: (path: string, init?: RequestInit) => Promise<Response> | Response = () => Response.json({ authenticated: true });
  let sleep: (ms: number) => Promise<void> = async () => {};
  const hooks: Hooks = { phase: () => {}, state: () => {}, status: () => {}, render: async () => true, notice: () => {}, displays: value => { received.push(value); return true; }, displayReset: () => { resets++; } };
  const c = new Client(hooks, { fetch: (async (path, init) => { fetches.push({ path: String(path), init }); return http(String(path), init); }) as typeof fetch,
    sleep: ms => sleep(ms), socket: () => {
      const s = new FakeSocket(); s.handler = value => {
        if (value.id === 0) return;
        queueMicrotask(() => s.frame({ id: value.id, result: value.method === 'state_read' ? domain() : value.method === 'display_subscribe' ? { subscription: S } : value.method === 'display_frame' ? { registered: true } : { pong: true } }));
      }; sockets.push(s); return s;
    } }); clients.push(c);
  return { c, hooks, sockets, fetches, received, resets: () => resets, setHttp: (v: typeof http) => { http = v; }, setSleep: (v: typeof sleep) => { sleep = v; },
    async ready(connection = C) { await c.start(); sockets.at(-1)!.frame({ event: 'welcome', connection_id: connection }); await tick(); expect(c.phase).toBe('ready'); } };
}
function headers(size: number): Record<string, string> {
  return { 'Content-Type': 'text/plain; charset=utf-8', 'Content-Length': String(size), 'Soda-Display-Bytes': String(size), 'Soda-Display-Id': I, 'Soda-Display-Version': R, 'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-store' };
}
function content(body: string): Response { return new Response(body, { headers: headers(new TextEncoder().encode(body).length) }); }
const queued = () => ({ operation_id: I, status: 'queued', effect: 'none', cleanup_incomplete: false, error: null, result: null });
describe('display WS transport alongside the existing ordered consumer', () => {
  it('binds subscriptions and readiness in reply order even when subsequent packets are already queued', async () => {
    const f = fixture(); await f.ready(); const manager = new DisplayClient(f.c);
    f.hooks.displays = packet => manager.receive(packet); f.hooks.displayReset = () => manager.reset();
    f.setHttp(() => content('body'));
    const m = { ...target, name: 'status', owner: { run_id: R, extension_id: 'fixture', scope: 'user' }, kind: 'panel', format: 'script-html', title: null, size: 320, collapsed: false, expires_at_ms: null };
    const s = f.sockets[0]!; s.handler = request => {
      if (request.id === 0) return;
      queueMicrotask(() => {
        if (request.method === 'display_subscribe') {
          s.frame({ id: request.id, result: { subscription: S } });
          if ((request.params?.pane_ids as string[]).length) s.frame({ ...metadata, displays: [m] });
        } else if (request.method === 'display_frame') {
          s.frame({ id: request.id, result: { registered: true } });
          if (request.params?.state === 'ready') s.frame({ event: 'display_message', subscription: S, message_id: R, ...target, data_json: '{"n":18446744073709551615}' });
        }
      });
    };
    try {
      manager.view([P], caps); await tick(); await tick(); expect(manager.views).toHaveLength(1);
      const seen: string[] = [];
      const renderer: DisplayRenderer = { render: () => { seen.push('render'); return true; }, data: raw => { seen.push(raw); return true; }, close: () => {} };
      manager.attach(target, renderer)!.ready(); await tick(); await tick();
      expect(seen).toEqual(['render', '{"n":18446744073709551615}']); expect(f.c.phase).toBe('ready');
    } finally { const closing = manager.dispose(); f.c.dispose(); await closing.catch(() => {}); }
  });
  it('parses a display event only once while retaining the original packet family budgets', async () => {
    const f = fixture(); await f.ready(); const parse = vi.spyOn(JSON, 'parse');
    try {
      f.sockets[0]!.frame(metadata); await tick();
      expect(parse.mock.calls.filter(([raw]) => raw === JSON.stringify(metadata))).toHaveLength(1);
    } finally { parse.mockRestore(); }
  });
  it('registers canonical resources and ACKs metadata / exact encoded data only after synchronous consumption', async () => {
    const f = fixture(); await f.ready(); const s = f.sockets[0]!;
    expect(await f.c.displaySubscribe([P], caps)).toBe(S);
    expect(s.sent.find(r => r.method === 'display_subscribe')?.params).toEqual({ pane_ids: [P], capabilities: caps });
    const original = f.hooks.displays!;
    f.hooks.displays = value => { expect(s.sent.filter(r => r.method === 'display_ack')).toHaveLength(f.received.length); return original(value); };
    s.frame(metadata); await tick();
    const value = { event: 'display_message', subscription: S, message_id: R, ...target, data_json: '{"max":18446744073709551615}' };
    s.frame(value); await tick();
    expect(f.received).toEqual([metadata, value]);
    expect(s.sent.filter(r => r.method === 'display_ack')).toEqual([
      { id: 0, method: 'display_ack', params: { subscription: S, message_id: I } }, { id: 0, method: 'display_ack', params: { subscription: S, message_id: R } },
    ]);
    expect(await f.c.displayFrame(S, target, 'ready')).toBe(true);
    expect(s.sent.find(r => r.method === 'display_frame')?.params).toEqual({ subscription: S, ...target, state: 'ready' });
  });
  it('keeps ACK/reply progress while the consumer starts an unfinished body read and readiness RPC outside receive', async () => {
    const f = fixture(); await f.ready(); const response = deferred<Response>();
    f.setHttp(path => path.endsWith('/content') ? response.promise : Response.json({ authenticated: true }));
    let body!: Promise<string>, ready!: Promise<boolean>;
    f.hooks.displays = () => { body = f.c.displayContent(target); ready = f.c.displayFrame(S, target, 'ready'); return true; };
    f.sockets[0]!.frame(metadata); await tick();
    expect(f.sockets[0]!.sent.some(r => r.method === 'display_ack')).toBe(true); expect(await ready).toBe(true);
    response.resolve(content('body')); expect(await body).toBe('body');
  });
  it.each(['missing', 'false', 'async'] as const)('fails closed without ACK for a %s consumer', async kind => {
    const f = fixture(); await f.ready();
    f.hooks.displays = kind === 'missing' ? undefined : kind === 'false' ? () => false : (async () => true) as unknown as NonNullable<Hooks['displays']>;
    f.sockets[0]!.frame(metadata); await tick(); expect(f.c.phase).toBe('protocol_error');
    expect(f.sockets[0]!.sent.some(r => r.method === 'display_ack')).toBe(false);
  });
  it('does not ACK after a consumer synchronously invalidates the physical connection', async () => {
    const f = fixture(); await f.ready(); const before = f.resets();
    f.hooks.displays = () => { f.c.dispose(); return true; }; f.sockets[0]!.frame(metadata); await tick();
    expect(f.resets()).toBe(before + 1); expect(f.sockets[0]!.sent.some(r => r.method === 'display_ack')).toBe(false);
  });
  it('rejects malformed display events and an old queued resource job without replay onto the replacement socket', async () => {
    const f = fixture(); await f.ready(); const gate = deferred<void>(); f.setSleep(() => gate.promise);
    const subscribing = f.c.displaySubscribe([P], caps); await tick(); f.setSleep(async () => {}); await f.ready(R);
    gate.resolve(); await expect(subscribing).rejects.toThrow('stale_connection');
    expect(f.sockets.every(s => !s.sent.some(r => r.method === 'display_subscribe'))).toBe(true);
    f.sockets.at(-1)!.frame({ ...metadata, epoch: 1 }); await tick(); expect(f.c.phase).toBe('protocol_error');
  });
});
describe('raw bounded body read ownership', () => {
  it('reads UTF8 across chunks with exact byte/target headers and current same-origin connection, not JSON', async () => {
    const f = fixture(); await f.ready();
    const stream = new ReadableStream<Uint8Array>({ start(c) { c.enqueue(new Uint8Array([0xe7])); c.enqueue(new Uint8Array([0x95, 0x8c])); c.close(); } });
    f.setHttp(() => new Response(stream, { headers: headers(3) })); expect(await f.c.displayContent(target)).toBe('界');
    const request = f.fetches.at(-1)!;
    expect(request.path).toBe('/api/v1/displays/content'); expect(request.init?.headers).toEqual({ 'Content-Type': 'application/json', 'Soda-Connection-Id': C });
    expect(request.init?.credentials).toBe('same-origin'); expect(request.init?.cache).toBe('no-store'); expect(JSON.parse(request.init!.body as string)).toEqual(target);
    f.setHttp(() => content('not JSON')); expect(await f.c.displayContent(target)).toBe('not JSON'); f.setHttp(() => content('')); expect(await f.c.displayContent(target)).toBe('');
  });
  it.each([
    ['Soda-Display-Id', S], ['Soda-Display-Version', S], ['Soda-Display-Bytes', '01'], ['Soda-Display-Bytes', ''], ['Content-Length', '2'],
    ['Content-Type', 'text/html'], ['X-Content-Type-Options', ''], ['Cache-Control', 'public'],
  ])('rejects invalid %s response metadata', async (name, value) => {
    const f = fixture(); await f.ready(); f.setHttp(() => { const response = content('abc'); response.headers.set(name, value); return response; });
    await expect(f.c.displayContent(target)).rejects.toBeInstanceOf(ProtocolError);
  });
  it('rejects malformed UTF8, actual excess/truncation and a declared body above 2MiB', async () => {
    const f = fixture(); await f.ready();
    for (const response of [new Response(new Uint8Array([0xff]), { headers: headers(1) }), new Response('ab', { headers: headers(1) }), new Response('a', { headers: headers(2) }), new Response('', { headers: headers(2097153) })]) {
      f.setHttp(() => response); await expect(f.c.displayContent(target)).rejects.toBeInstanceOf(ProtocolError);
    }
  });
  it('retains both permits across abort and a new generation until the actual fetch result arrives', async () => {
    const f = fixture(); await f.ready(); const first = deferred<Response>(), second = deferred<Response>(), cancel = deferred<void>(); let requested = 0;
    f.setHttp(path => path.endsWith('/content') ? (++requested === 1 ? first.promise : second.promise) : Response.json({ authenticated: true }));
    const a = f.c.displayContent(target, cancel.promise).catch(e => e), b = f.c.displayContent(target).catch(e => e);
    try {
      await expect(f.c.displayContent(target)).rejects.toThrow('busy'); cancel.resolve(); await tick();
      expect((f.fetches.find(r => r.path.endsWith('/content'))!.init!.signal as AbortSignal).aborted).toBe(true);
      await f.ready(R); await expect(f.c.displayContent(target)).rejects.toThrow('busy'); expect(requested).toBe(2);
    } finally { first.resolve(content('stale')); second.resolve(content('stale')); }
    expect(await a).toBeInstanceOf(OperationError); expect(await b).toBeInstanceOf(OperationError);
    f.setHttp(() => content('current')); expect(await f.c.displayContent(target)).toBe('current'); expect((f.fetches.at(-1)!.init!.headers as Record<string, string>)['Soda-Connection-Id']).toBe(R);
  });
  it('retains each permit until a real reader cancellation promise settles', async () => {
    const f = fixture(); await f.ready(); const cancellations = [deferred<void>(), deferred<void>()]; let requested = 0;
    f.setHttp(() => { const gate = cancellations[requested++]; if (!gate) return content('unexpected third read'); const stream = new ReadableStream<Uint8Array>({ cancel: () => gate.promise }); return new Response(stream, { headers: { ...headers(0), 'Soda-Display-Version': S } }); });
    const a = f.c.displayContent(target).catch(e => e), b = f.c.displayContent(target).catch(e => e); await tick();
    try { await expect(f.c.displayContent(target)).rejects.toThrow('busy'); expect(requested).toBe(2); }
    finally { cancellations.forEach(c => c.resolve()); await Promise.all([a, b]); }
    expect(await a).toBeInstanceOf(ProtocolError); expect(await b).toBeInstanceOf(ProtocolError);
    f.setHttp(() => content('released')); expect(await f.c.displayContent(target)).toBe('released');
  });
});
describe('caller-known mutation/result transport', () => {
  it('sends one immutable native mutation and reads only the caller-known result ID with the actual connection header', async () => {
    const f = fixture(); await f.ready(); f.setHttp(path => Response.json(path.endsWith('/read') ? { schema_version: 1, version: R, script_html_enabled: false } : queued()));
    expect((await f.c.displayPreferences()).script_html_enabled).toBe(false);
    expect(await f.c.displayMutate(I, { kind: 'settings', version: R, script_html_enabled: true })).toEqual(queued());
    const request = f.fetches.at(-1)!; expect(request.path).toBe('/api/v1/display-settings/change');
    expect(request.init?.headers).toEqual({ 'Content-Type': 'application/json', 'Soda-Connection-Id': C });
    expect(JSON.parse(request.init!.body as string)).toEqual({ operation_id: I, version: R, script_html_enabled: true });
    expect(await f.c.displayOperation(I, 'settings')).toEqual(queued());
    expect(f.fetches.at(-1)!.path).toBe('/api/v1/display-settings/operation'); expect(JSON.parse(f.fetches.at(-1)!.init!.body as string)).toEqual({ operation_id: I });
    expect(f.fetches.filter(r => r.path.endsWith('/change'))).toHaveLength(1);
  });
  it('treats lost/late mutation results as unknown and never replays them after reconnect', async () => {
    const f = fixture(); await f.ready(); const accepted = deferred<Response>();
    f.setHttp(path => path.endsWith('/change') ? accepted.promise : Response.json(path.endsWith('/operation') ? queued() : { authenticated: true }));
    const result = f.c.displayMutate(I, { kind: 'settings', version: R, script_html_enabled: true });
    await f.ready(R); accepted.resolve(Response.json(queued())); await expect(result).rejects.toThrow('outcome_unknown');
    expect(await f.c.displayOperation(I, 'settings')).toEqual(queued()); expect(f.fetches.filter(r => r.path.endsWith('/change'))).toHaveLength(1);
    expect((f.fetches.at(-1)!.init!.headers as Record<string, string>)['Soda-Connection-Id']).toBe(R);
  });
  it('distinguishes failed mutation observation from failed read and rejects mismatched result IDs', async () => {
    const f = fixture(); await f.ready(); f.setHttp(() => new Response('', { status: 503 }));
    await expect(f.c.displayMutate(I, { kind: 'dismiss', target })).rejects.toThrow('outcome_unknown');
    await expect(f.c.displayOperation(I, 'dismiss')).rejects.toThrow('unavailable');
    f.setHttp(() => Response.json({ ...queued(), operation_id: S })); await expect(f.c.displayOperation(I, 'action')).rejects.toBeInstanceOf(ProtocolError);
    await expect(f.c.displayMutate(I, { kind: 'action', target, action: 'go' })).rejects.toBeInstanceOf(ProtocolError);
    expect(f.fetches.filter(r => r.path.endsWith('/dismiss'))).toHaveLength(1); expect(f.fetches.filter(r => r.path.endsWith('/action'))).toHaveLength(1);
  });
});
