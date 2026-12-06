import { afterEach, describe, expect, it } from 'vitest';
import { DisplayClient, type DisplayRenderer, type DisplayTransport } from '../src/display-client';
import { OperationError, type Phase } from '../src/client';
import { ProtocolError } from '../src/protocol';
import { displayFrame, displayMetadata, displayOperation, displayPacket, displayTarget,
  type DisplayCapabilities, type DisplayIntent, type DisplayMetadata } from '../src/displays';

const P = '11111111-1111-4111-8111-111111111111', Q = '22222222-2222-4222-8222-222222222222', R = '33333333-3333-4333-8333-333333333333';
const caps: DisplayCapabilities = { panel: true, band: true, actions: true, script_html: true, collapse: true };
const tick = async () => { for (let i = 0; i < 100; i++) await Promise.resolve(); };
const cleanup: (() => void)[] = [];
function deferred<T>(cleanupValue: T) { let resolve!: (value: T) => void; const promise = new Promise<T>(r => { resolve = r; }); cleanup.push(() => resolve(cleanupValue)); return { promise, resolve }; }
function meta(pane = P, format = 'html'): DisplayMetadata { return displayMetadata({ pane_id: pane, id: crypto.randomUUID(), version: crypto.randomUUID(), name: 'status',
  owner: { run_id: R, extension_id: 'fixture', scope: 'user' }, kind: 'panel', format, title: null, size: 320, collapsed: false, expires_at_ms: null }); }
function renderer() {
  const renders: { format: string; content: string }[] = [], data: string[] = []; let closed = false;
  const value: DisplayRenderer = { render(format, content) { renders.push({ format, content }); return true; }, data(raw) { data.push(raw); return true; }, close() { closed = true; } };
  return { value, renders, data, closed: () => closed };
}
const managers: DisplayClient[] = [];
afterEach(async () => {
  const closing = managers.splice(0).map(manager => manager.dispose().catch(() => {}));
  for (const finish of cleanup.splice(0)) finish(); // Release fixture gates even after an assertion fails.
  await Promise.all(closing);
});
function fixture(notify?: () => void) {
  const subscriptions: { panes: string[]; caps: DisplayCapabilities; id: string }[] = [], frames: { subscription: string; target: unknown; state: string }[] = [];
  const bodies: { target: unknown; cancelled: Promise<void> | undefined }[] = [], mutations: { id: string; intent: DisplayIntent }[] = [];
  let subscribe: (id: string) => Promise<string> = async id => id;
  let body: DisplayTransport['displayContent'] = async () => 'body', frame: DisplayTransport['displayFrame'] = async () => true;
  const transport: DisplayTransport = {
    phase: 'ready' as Phase, displayGeneration: 1,
    async displaySubscribe(panes, caps, bound) { const id = crypto.randomUUID(); subscriptions.push({ panes, caps, id }); const result = await subscribe(id); bound?.(result); return result; },
    async displayFrame(subscription, target, state, applied) { displayFrame(subscription, target, state); frames.push({ subscription, target, state }); const result = await frame(subscription, target, state); applied?.(result); return result; },
    async displayContent(target, cancelled) { displayTarget(target); bodies.push({ target, cancelled }); return body(target, cancelled); },
    async displayMutate(id, intent) { mutations.push({ id, intent }); return displayOperation({ operation_id: id, status: 'succeeded', effect: intent.kind === 'action' ? 'enqueued' : 'applied', cleanup_incomplete: false, error: null,
      result: intent.kind === 'action' ? { enqueued: true } : { closed: true } }, intent.kind); },
    async displayOperation(id, kind) { return displayOperation({ operation_id: id, status: 'uncertain', effect: 'unknown', cleanup_incomplete: false, error: null, result: null }, kind); },
  };
  const manager = new DisplayClient(transport, notify); managers.push(manager);
  return { manager, transport, subscriptions, frames, bodies, mutations,
    setBody: (fn: typeof body) => { body = fn; }, setFrame: (fn: typeof frame) => { frame = fn; }, setSubscribe: (fn: typeof subscribe) => { subscribe = fn; },
    async view(panes = [P], capabilities = caps) { manager.view(panes, capabilities); await tick(); },
    snapshot(values: DisplayMetadata[], subscription = subscriptions.at(-1)!.id) {
      const raw = { event: 'displays_changed', subscription, message_id: crypto.randomUUID(), epoch: crypto.randomUUID(), displays: values };
      return manager.receive(displayPacket(raw, JSON.stringify(raw).length)!);
    },
    data(metadata: DisplayMetadata, rawJSON: string, subscription = subscriptions.at(-1)!.id) {
      const raw = { event: 'display_message', subscription, message_id: crypto.randomUUID(), pane_id: metadata.pane_id, id: metadata.id, version: metadata.version, data_json: rawJSON };
      return manager.receive(displayPacket(raw, JSON.stringify(raw).length)!);
    },
  };
}
describe('current display resource ownership', () => {
  it('waits for body, a blank channel and server readiness ACK before one render, then hands exact data to the current port', async () => {
    const f = fixture(), metadata = meta(P, 'script-html'), response = deferred<string>('cancelled fixture'), registered = deferred<boolean>(false);
    f.setBody(() => response.promise); f.setFrame((_s, _t, state) => state === 'ready' ? registered.promise : Promise.resolve(true));
    await f.view(); expect(f.manager.metadataReady).toBe(false); f.snapshot([metadata]); expect(f.manager.metadataReady).toBe(true); const r = renderer(), lease = f.manager.attach(metadata, r.value)!; await tick();
    expect(f.bodies).toHaveLength(1); expect(f.frames).toEqual([]); expect(r.renders).toEqual([]);
    response.resolve('<p>body</p>'); await tick(); expect(f.frames).toEqual([]); lease.ready(); await tick();
    expect(f.frames.map(v => v.state)).toEqual(['ready']); expect(r.renders).toEqual([]); expect(f.data(metadata, '{}')).toBe(false);
    registered.resolve(true); await tick(); expect(r.renders).toEqual([{ format: 'script-html', content: '<p>body</p>' }]);
    expect(f.data(metadata, '{"max":18446744073709551615}')).toBe(true); expect(r.data).toEqual(['{"max":18446744073709551615}']);
    f.snapshot([metadata]); lease.ready(); await tick(); expect(r.renders).toHaveLength(1); expect(f.frames.filter(v => v.state === 'ready')).toHaveLength(1);
  });
  it('keeps two pipelines across cancelled reads and admits the next face only after the actual old read settles', async () => {
    const f = fixture(), entries = [meta(), meta(), meta()], first = deferred<string>('cancelled fixture'), second = deferred<string>('cancelled fixture'); let calls = 0;
    f.setBody(() => ++calls === 1 ? first.promise : calls === 2 ? second.promise : Promise.resolve('third'));
    await f.view(); f.snapshot(entries); const renderers = entries.map(() => renderer());
    entries.forEach((m, i) => f.manager.attach(m, renderers[i]!.value)!.ready()); await tick();
    expect(f.bodies).toHaveLength(2); f.manager.collapse(entries[0]!, true); f.manager.collapse(entries[1]!, true); await tick();
    expect(f.bodies).toHaveLength(2); expect(renderers[0]!.closed()).toBe(true);
    first.resolve('old'); second.resolve('old'); await tick(); expect(f.bodies).toHaveLength(3);
    expect(renderers[0]!.renders).toEqual([]); expect(renderers[1]!.renders).toEqual([]); expect(renderers[2]!.renders).toEqual([{ format: 'html', content: 'third' }]);
  });
  it('serializes old ready, closed and replacement ready for the same version before allowing the new render', async () => {
    const f = fixture(), metadata = meta(), oldReady = deferred<boolean>(false); let readies = 0;
    f.setFrame((_s, _t, state) => state === 'ready' && ++readies === 1 ? oldReady.promise : Promise.resolve(true));
    await f.view(); f.snapshot([metadata]); const old = renderer(); f.manager.attach(metadata, old.value)!.ready(); await tick();
    f.manager.collapse(metadata, true); f.manager.collapse(metadata, false); const current = renderer(); f.manager.attach(metadata, current.value)!.ready(); await tick();
    expect(f.frames.map(v => v.state)).toEqual(['ready']); expect(current.renders).toEqual([]);
    oldReady.resolve(true); await tick(); expect(f.frames.map(v => v.state)).toEqual(['ready', 'closed', 'ready']);
    expect(old.renders).toEqual([]); expect(current.renders).toHaveLength(1);
  });
  it('acknowledges already-sent old data while a same-version hidden renderer is replaced', async () => {
    const f=fixture(), metadata=meta(P,'script-html'), closed=deferred<boolean>(false);
    f.setFrame((_s,_t,state)=>state==='closed'?closed.promise:Promise.resolve(true));
    await f.view(); f.snapshot([metadata]); const old=renderer(); f.manager.attach(metadata,old.value)!.ready(); await tick();
    f.manager.visibility(metadata,false); expect(old.closed()).toBe(true); expect(f.data(metadata,'{"old":1}')).toBe(true);
    f.manager.visibility(metadata,true); const current=renderer(); f.manager.attach(metadata,current.value)!.ready(); await tick();
    expect(f.data(metadata,'{"old":2}')).toBe(true); expect(current.data).toEqual([]); expect(current.renders).toEqual([]);
    closed.resolve(true); await tick(); expect(f.frames.map(frame=>frame.state)).toEqual(['ready','closed','ready']);
    expect(f.data(metadata,'{"new":1}')).toBe(true); expect(current.data).toEqual(['{"new":1}']);
  });
  it('releases ordinary hidden and collapsed state when a face becomes an app view', async () => {
    const f=fixture(), metadata=meta(); await f.view(); f.snapshot([metadata]);
    f.manager.ordinary(metadata,true,false); expect(f.manager.views[0]?.collapsed).toBe(true);
    const refused=renderer(); expect(f.manager.attach(metadata,refused.value)).toBeNull();
    f.manager.releaseOrdinary(metadata); expect(f.manager.views[0]?.collapsed).toBe(false);
    const app=renderer(); f.manager.attach(metadata,app.value)!.ready(); await tick();
    expect(app.renders).toHaveLength(1); f.manager.collapse(metadata,true);
    f.manager.ordinary(metadata,false,true); f.manager.releaseOrdinary(metadata);
    expect(f.manager.views[0]?.collapsed).toBe(true);
  });
  it('rejects old version callbacks/data after update and never renders a late old body', async () => {
    const f = fixture(), oldMeta = meta(P, 'script-html'), currentMeta = displayMetadata({ ...oldMeta, version: crypto.randomUUID(), title: 'new' }), oldBody = deferred<string>('cancelled fixture');
    let bodies = 0; f.setBody(() => ++bodies === 1 ? oldBody.promise : Promise.resolve('current'));
    await f.view(); f.snapshot([oldMeta]); const old = renderer(), stale = f.manager.attach(oldMeta, old.value)!; await tick();
    f.snapshot([currentMeta]); const current = renderer(); f.manager.attach(currentMeta, current.value)!.ready(); stale.ready(); stale.failed('navigated'); stale.action({ action: 'stale' }); stale.close();
    oldBody.resolve('late'); await tick(); expect(old.closed()).toBe(true); expect(old.renders).toEqual([]); expect(current.renders).toEqual([{ format: 'script-html', content: 'current' }]);
    expect(f.mutations).toEqual([]); expect(f.data(oldMeta, '{}')).toBe(true); expect(current.data).toEqual([]);
  });
  it('coalesces rapid view changes and ignores the old subscription without rewriting its identity', async () => {
    const f = fixture(), first = deferred<string>(crypto.randomUUID()), second = deferred<string>(crypto.randomUUID()); let calls = 0;
    f.setSubscribe(() => ++calls === 1 ? first.promise : second.promise);
    f.manager.view([P], caps); await tick(); const old = f.subscriptions[0]!.id;
    f.manager.view([Q], caps); first.resolve(old); await tick(); expect(f.subscriptions).toHaveLength(2);
    const current = f.subscriptions[1]!.id; second.resolve(current); await tick(); f.snapshot([meta()], old); expect(f.manager.views).toEqual([]);
    expect(() => f.snapshot([meta(P)], current)).toThrow(ProtocolError); f.snapshot([meta(Q)], current); expect(f.manager.views).toHaveLength(1);
  });
  it('reconciles the latest desired view even when the consumer changes it inside subscription publication', async () => {
    let f!: ReturnType<typeof fixture>, switched = false;
    f = fixture(() => { if (!switched && f?.subscriptions.length === 1) { switched = true; f.manager.view([Q], caps); } });
    await f.view(); await tick(); expect(f.subscriptions.at(-1)?.panes).toEqual([Q]);
    f.snapshot([meta(Q)]); expect(f.manager.views).toHaveLength(1);
  });
  it('keeps local disclosure state through a failed-close subscription renewal and never leaves an old prepared frame usable', async () => {
    const f = fixture(), metadata = meta(); let closed = false;
    f.setFrame(async (_s, _t, state) => { if (state === 'closed' && !closed) { closed = true; throw new OperationError('busy'); } return true; });
    await f.view(); f.snapshot([metadata]); const r = renderer(); f.manager.attach(metadata, r.value)!.ready(); await tick();
    f.manager.collapse(metadata, true); await tick(); expect(f.subscriptions).toHaveLength(2); expect(r.closed()).toBe(true);
    f.snapshot([metadata]); expect(f.manager.views[0]?.collapsed).toBe(true);
    const hidden = renderer(); expect(f.manager.attach(metadata, hidden.value)).toBeNull(); expect(hidden.closed()).toBe(true); expect(f.bodies).toHaveLength(1);
  });
  it('treats body failures as local observations and permits explicit read retry without a server report', async () => {
    const f = fixture(), metadata = meta(); f.setBody(async () => { throw new OperationError('busy'); });
    await f.view(); f.snapshot([metadata]); const old = renderer(); f.manager.attach(metadata, old.value)!.ready(); await tick();
    expect(f.manager.views[0]?.error).toBe('busy'); expect(old.closed()).toBe(true); expect(f.mutations).toEqual([]);
    f.setBody(async () => 'retried'); f.manager.retry(metadata); const current = renderer(); f.manager.attach(metadata, current.value)!.ready(); await tick();
    expect(current.renders).toEqual([{ format: 'html', content: 'retried' }]); expect(f.mutations).toEqual([]);
  });
  it('reports only the current failed renderer once, and restores it only after an explicit new version', async () => {
    const f = fixture(), metadata = meta(P, 'script-html');
    // Hold the report outcome unknown to exercise local suppression before server confirmation.
    f.transport.displayMutate = async (id, intent) => { f.mutations.push({ id, intent }); throw new OperationError('outcome_unknown'); };
    await f.view(); f.snapshot([metadata]); const r = renderer(), lease = f.manager.attach(metadata, r.value)!; lease.ready(); await tick();
    lease.failed('navigated'); lease.failed('unresponsive'); await tick();
    expect(f.mutations).toHaveLength(1); expect(f.mutations[0]?.intent.kind).toBe('report'); expect(r.closed()).toBe(true);
    f.manager.collapse(metadata, true); f.manager.collapse(metadata, false); const blocked = renderer(); expect(f.manager.attach(metadata, blocked.value)).toBeNull();
    f.manager.reset(); await f.view(); f.snapshot([metadata]); expect(f.manager.views[0]?.error).toBe('navigated');
    const next = displayMetadata({ ...metadata, version: crypto.randomUUID() }); f.snapshot([next]); const current = renderer(); f.manager.attach(next, current.value)!.ready(); await tick();
    expect(current.renders).toHaveLength(1); expect(f.mutations).toHaveLength(1);
  });
  it('does not treat dismissed intent admission as closure and forwards actions only from the current ready attachment', async () => {
    const f = fixture(), metadata = meta(); await f.view(); f.snapshot([metadata]); const r = renderer(), lease = f.manager.attach(metadata, r.value)!;
    expect(lease.action({ action: 'early' })).toBeNull(); lease.ready(); await tick();
    const sent = lease.action({ action: 'save', data: { value: 'ok' } }); expect(sent?.kind).toBe('action'); await tick();
    expect(f.mutations[0]?.intent).toEqual({ kind: 'action', target: { pane_id: metadata.pane_id, id: metadata.id, version: metadata.version }, action: 'save', data: { value: 'ok' } });
    f.manager.dismiss(metadata); await tick(); expect(f.manager.views).toHaveLength(1); expect(r.closed()).toBe(false);
    f.snapshot([]); expect(r.closed()).toBe(true); expect(lease.action({ action: 'late' })).toBeNull(); expect(f.manager.views).toEqual([]);
  });
  it('rejects non-current capability/metadata changes and closes duplicate attachments without replacing the owner', async () => {
    const f = fixture(), metadata = meta(); await f.view([P], { ...caps, script_html: false });
    expect(() => f.snapshot([meta(P, 'script-html')])).toThrow(ProtocolError); f.snapshot([metadata]);
    const first = renderer(), second = renderer(); f.manager.attach(metadata, first.value)!.ready(); expect(f.manager.attach(metadata, second.value)).toBeNull();
    expect(second.closed()).toBe(true); await tick(); expect(first.renders).toHaveLength(1);
    expect(() => f.snapshot([displayMetadata({ ...metadata, title: 'same version changed' })])).toThrow(ProtocolError);
  });
  it('joins actual pending reads on dispose, returns the same join promise, and never renders their late body', async () => {
    const f = fixture(), metadata = meta(), pending = deferred<string>('cancelled fixture'); let cancelled = false;
    f.setBody((_target, cancel) => { void cancel?.then(() => { cancelled = true; }); return pending.promise; });
    await f.view(); f.snapshot([metadata]); const r = renderer(); f.manager.attach(metadata, r.value)!.ready(); await tick();
    let finished = false; const closing = f.manager.dispose(); void closing.then(() => { finished = true; }); expect(f.manager.dispose()).toBe(closing);
    await tick(); expect(cancelled).toBe(true); expect(finished).toBe(false); expect(f.subscriptions.at(-1)?.panes).toEqual([]);
    pending.resolve('late'); await closing; expect(finished).toBe(true); expect(r.renders).toEqual([]); expect(r.closed()).toBe(true);
  });
  it('never places a queued view subscription after the final unsubscribe when disposed during an old resource drain', async () => {
    const f = fixture(), metadata = meta(), ready = deferred<boolean>(false); f.setFrame((_s, _t, state) => state === 'ready' ? ready.promise : Promise.resolve(true));
    await f.view(); f.snapshot([metadata]); const r = renderer(); f.manager.attach(metadata, r.value)!.ready(); await tick();
    f.manager.view([Q], caps); await tick(); const closing = f.manager.dispose(); await tick(); ready.resolve(true); await closing; await tick();
    expect(f.subscriptions.map(s => s.panes)).toEqual([[P], []]); expect(r.renders).toEqual([]);
  });
  it('propagates standalone unsubscribe failure rather than claiming that server resource cleanup succeeded', async () => {
    const f = fixture(); await f.view(); f.setSubscribe(async () => { throw new OperationError('unavailable'); });
    await expect(f.manager.dispose()).rejects.toThrow('unavailable');
  });
});

describe('local disclosure across author publications',()=>{
 it('keeps explicit collapsed and open choices for the face ID through new body versions',async()=>{
  const f=fixture(),first={...meta(),name:'first'},second={...meta(),name:'second',collapsed:true};await f.view();f.snapshot([first,second]);
  f.manager.collapse(first,true);f.manager.collapse(second,false);
  const latest=[{...first,version:crypto.randomUUID()},{...second,version:crypto.randomUUID()}];f.snapshot(latest);await tick();
  expect(f.manager.views.map(view=>[view.metadata.id,view.collapsed])).toEqual([[first.id,true],[second.id,false]]);
  const hidden=renderer();expect(f.manager.attach(latest[0]!,hidden.value)).toBeNull();expect(hidden.closed()).toBe(true);
 });
 it('forgets choices outside the current capable face set and uses the author initial state again',async()=>{
  const f=fixture(),metadata={...meta(),collapsed:true};await f.view();f.snapshot([metadata]);f.manager.collapse(metadata,false);
  await f.view([P],{...caps,panel:false});f.snapshot([]);await f.view();f.snapshot([metadata]);expect(f.manager.views[0]!.collapsed).toBe(true);
  const fresh={...metadata,id:crypto.randomUUID(),version:crypto.randomUUID(),collapsed:false};f.snapshot([fresh]);expect(f.manager.views[0]!.collapsed).toBe(false);
 });
});
