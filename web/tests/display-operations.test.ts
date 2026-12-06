import { afterEach, describe, expect, it, vi } from 'vitest';
import { DisplayOperations, type OperationTransport } from '../src/display-operations';
import { displayOperation, type DisplayIntent } from '../src/displays';
import { OperationError } from '../src/client';

const V = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const intent = (): DisplayIntent => ({ kind: 'settings', version: V, script_html_enabled: true });
const tick = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };
function deferred<T>() { let resolve!: (value: T) => void; const promise = new Promise<T>(r => { resolve = r; }); return { promise, resolve }; }
const queued = (id: string) => displayOperation({ operation_id: id, status: 'queued', effect: 'none', cleanup_incomplete: false, error: null, result: null }, 'settings');
const saved = (id: string) => displayOperation({ operation_id: id, status: 'succeeded', effect: 'applied', cleanup_incomplete: false, error: null,
  result: { preferences: { schema_version: 1, version: V, script_html_enabled: true }, changed: true } }, 'settings');
const stores: DisplayOperations[] = [];
afterEach(() => { for (const store of stores.splice(0)) store.dispose(); vi.useRealTimers(); });
function fixture() {
  vi.useFakeTimers(); const sends: { id: string; intent: DisplayIntent }[] = [], reads: string[] = [];
  let send: OperationTransport['displayMutate'] = async id => queued(id), read: OperationTransport['displayOperation'] = async id => queued(id);
  const store = new DisplayOperations({ displayMutate: (id, intent) => { sends.push({ id, intent }); return send(id, intent); },
    displayOperation: (id, kind, cancelled) => { reads.push(id); return read(id, kind, cancelled); } });
  stores.push(store); store.setConnected(true);
  return { store, sends, reads, setSend: (fn: typeof send) => { send = fn; }, setRead: (fn: typeof read) => { read = fn; } };
}
describe('known operation ownership independent of a dialog', () => {
  it('records a complete immutable intent before one send and retains it after the UI closes', async () => {
    const f = fixture(), id = crypto.randomUUID(), original = intent(); const pending = deferred<ReturnType<typeof queued>>(); f.setSend(() => pending.promise);
    expect(f.store.submit(id, original).id).toBe(id); expect(f.store.get(id)?.sending).toBe(true);
    expect(Object.isFrozen(f.sends[0]!.intent)).toBe(true); (original as Extract<DisplayIntent, { kind: 'settings' }>).script_html_enabled = false;
    expect(f.sends[0]!.intent).toEqual(intent()); expect(() => f.store.submit(id, intent())).toThrow('conflict');
    // A dialog has no disposal authority over this application-scoped owner.
    pending.resolve(queued(id)); await tick(); await vi.advanceTimersByTimeAsync(2000);
    expect(f.reads).toEqual([id]); expect(f.sends).toHaveLength(1);
  });
  it('uses at most thirty automatic result reads cumulatively, then permits explicit reads without mutation', async () => {
    const f = fixture(), id = crypto.randomUUID(); f.store.submit(id, intent()); await tick();
    await vi.advanceTimersByTimeAsync(20000); expect(f.reads).toHaveLength(10);
    f.store.setConnected(false); await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toHaveLength(10);
    f.store.setConnected(true); await vi.advanceTimersByTimeAsync(50000);
    expect(f.reads).toHaveLength(30); expect(f.store.get(id)?.polls).toBe(30); expect(f.store.get(id)?.automatic).toBe(false);
    await f.store.read(id); expect(f.reads).toHaveLength(31); expect(f.store.get(id)?.polls).toBe(30);
    await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toHaveLength(31); expect(f.sends).toHaveLength(1);
  });
  it('cancels stale observations and ignores their late result, while resuming only reads on the new connection', async () => {
    const f = fixture(), id = crypto.randomUUID(), stale = deferred<ReturnType<typeof queued>>(); let cancelled = false;
    f.setRead((_id, _kind, cancel) => { void cancel?.then(() => { cancelled = true; }); return stale.promise; });
    f.store.submit(id, intent()); await tick(); await vi.advanceTimersByTimeAsync(2000);
    f.store.setConnected(false); f.store.setConnected(true); await tick(); expect(cancelled).toBe(true);
    stale.resolve(saved(id)); await tick(); expect(f.store.get(id)?.record?.status).toBe('queued');
    f.setRead(async id => saved(id)); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.record?.status).toBe('succeeded'); expect(f.sends).toHaveLength(1); expect(f.store.get(id)?.polls).toBe(2);
  });
  it('retains unknown sends, reads their result, and never retries a mutation after an error', async () => {
    const f = fixture(), id = crypto.randomUUID(); f.setSend(async () => { throw new OperationError('outcome_unknown'); });
    f.store.submit(id, intent()); await tick(); expect(f.store.get(id)?.error).toBe('outcome_unknown');
    f.setRead(async () => { throw new OperationError('not_found'); }); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.needsTracking).toBe(true);
    expect(f.store.get(id)?.forgetAllowed).toBe(true);
    f.setRead(async id => saved(id)); await f.store.read(id);
    expect(f.store.get(id)?.record?.effect).toBe('applied'); expect(f.sends).toHaveLength(1);
    expect(f.store.get(id)?.needsTracking).toBe(false);
  });
  it('does not observe before the original send settles, so a late send cannot overwrite an observed result', async () => {
    const f = fixture(), id = crypto.randomUUID(), pending = deferred<ReturnType<typeof queued>>(); f.setSend(() => pending.promise);
    f.store.submit(id, intent()); await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toEqual([]);
    f.store.setConnected(false); f.store.setConnected(true); await f.store.read(id); expect(f.reads).toEqual([]);
    pending.resolve(queued(id)); await tick(); f.setRead(async id => saved(id)); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.record?.status).toBe('succeeded'); expect(f.sends).toHaveLength(1);
  });
  it('treats expired/not-found as unconfirmed execution and keeps the ID for explicit reads', async () => {
    const f = fixture(), id = crypto.randomUUID(); f.setRead(async () => { throw new OperationError('not_found'); });
    f.store.submit(id, intent()); await tick(); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.error).toBe('not_found'); expect(f.store.get(id)?.record?.status).toBe('queued');
    expect(f.store.get(id)?.forgetAllowed).toBe(true);
    await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toHaveLength(1);
    f.setRead(async id => saved(id)); await f.store.read(id); expect(f.store.get(id)?.record?.status).toBe('succeeded'); expect(f.sends).toHaveLength(1);
    expect(f.store.get(id)?.forgetAllowed).toBe(false);
  });
  it('preserves completed unknown effect/cleanup and stops automatic observation of actual completion', async () => {
    const f = fixture(), id = crypto.randomUUID();
    const unknown = displayOperation({ ...queued(id), status: 'uncertain', effect: 'applied', cleanup_incomplete: true, error: 'persistence_failed',
      result: { preferences: { schema_version: 1, version: V, script_html_enabled: true }, changed: true } }, 'settings');
    f.setRead(async () => unknown); f.store.submit(id, intent()); await tick(); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.record).toEqual(unknown); expect(f.store.get(id)?.needsTracking).toBe(true);
    await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toHaveLength(1);
  });
  it('bounds ownership at 32 and evicts only a settled record, never pending or interrupted unknown IDs', async () => {
    const f = fixture(), ids = Array.from({ length: 32 }, () => crypto.randomUUID());
    for (const id of ids) f.store.submit(id, intent()); await tick();
    expect(() => f.store.submit(crypto.randomUUID(), intent())).toThrow('busy'); expect(f.sends).toHaveLength(32);
    f.setRead(async id => saved(id)); await f.store.read(ids[0]!);
    const next = crypto.randomUUID(); f.store.submit(next, intent()); await tick();
    expect(f.store.views).toHaveLength(32); expect(f.store.get(ids[0]!)).toBeNull(); expect(f.store.get(ids[1]!)).not.toBeNull(); expect(f.store.get(next)?.id).toBe(next);
  });
  it('refuses a new display write when capacity only contains completed uncertain results', async () => {
    const f = fixture(), ids = Array.from({ length: 32 }, () => crypto.randomUUID());
    f.setSend(async id => displayOperation({
      ...queued(id), status: 'uncertain', effect: 'unknown', error: 'persistence_failed',
      result: { preferences: { schema_version: 1, version: V, script_html_enabled: false }, changed: false },
    }, 'settings'));
    for (const id of ids) f.store.submit(id, intent());
    await tick();
    expect(f.store.views.every(entry => entry.record?.status === 'uncertain' && entry.needsTracking)).toBe(true);
    expect(() => f.store.submit(crypto.randomUUID(), intent())).toThrow('busy');
    expect(f.store.views.map(entry => entry.id)).toEqual(ids);
    expect(f.sends).toHaveLength(32);
    const id = ids[0]!;
    const pending = deferred<ReturnType<typeof queued>>();
    f.setRead(() => pending.promise);
    const reading = f.store.read(id);
    expect(() => f.store.forget(id)).toThrow('busy');
    pending.resolve(f.store.get(id)!.record!);
    await reading;
    expect(f.store.get(id)?.forgetAllowed).toBe(true);
    f.store.forget(id);
    expect(f.store.get(id)).toBeNull();
    expect(f.sends).toHaveLength(32);
    expect(f.reads).toEqual([id]);
    expect(f.store.submit(crypto.randomUUID(), intent()).sending).toBe(true);
  });
  it('coalesces manual observation and survives a synchronous transport read error without a stuck reading flag', async () => {
    const f = fixture(), id = crypto.randomUUID(), pending = deferred<ReturnType<typeof queued>>();
    f.store.submit(id, intent()); await tick(); f.setRead(() => pending.promise);
    const a = f.store.read(id), b = f.store.read(id); await tick(); expect(f.reads).toHaveLength(1);
    pending.resolve(queued(id)); await Promise.all([a, b]);
    f.setRead(() => { throw new OperationError('unavailable'); }); await f.store.read(id);
    expect(f.store.get(id)?.reading).toBe(false); expect(f.store.get(id)?.error).toBe('unavailable');
    f.setRead(async id => saved(id)); await f.store.read(id); expect(f.store.get(id)?.record?.status).toBe('succeeded');
  });
  it('fails mismatched result IDs without applying another intent and never resets the poll limit', async () => {
    const f = fixture(), id = crypto.randomUUID(); f.setRead(async () => queued(crypto.randomUUID()));
    f.store.submit(id, intent()); await tick(); await vi.advanceTimersByTimeAsync(2000);
    expect(f.store.get(id)?.error).toBe('protocol_error'); expect(f.store.get(id)?.record?.operation_id).toBe(id);
    await vi.advanceTimersByTimeAsync(100000); expect(f.reads).toHaveLength(1); expect(f.sends).toHaveLength(1);
  });
  it('disposes only UI observation and retains one accepted mutation without cancellation or replay', async () => {
    const f = fixture(), id = crypto.randomUUID(), pending = deferred<ReturnType<typeof queued>>(); f.setSend(() => pending.promise);
    f.store.submit(id, intent()); f.store.dispose(); pending.resolve(queued(id)); await tick(); await vi.advanceTimersByTimeAsync(100000);
    expect(f.sends).toHaveLength(1); expect(f.reads).toHaveLength(0); expect(() => f.store.submit(crypto.randomUUID(), intent())).toThrow('unavailable');
  });
  it('waits for an old write and read to settle and suppresses both late results', async () => {
    const f = fixture(), reading = crypto.randomUUID(), writing = crypto.randomUUID();
    const delayedRead = deferred<ReturnType<typeof queued>>(), delayedWrite = deferred<ReturnType<typeof queued>>();
    let readCancelled = false, retired = false;
    f.store.submit(reading, intent()); await tick();
    f.setRead((_id, _kind, cancelled) => {
      void cancelled?.then(() => { readCancelled = true; });
      return delayedRead.promise;
    });
    const read = f.store.read(reading); await tick();
    f.setSend(() => delayedWrite.promise);
    f.store.submit(writing, intent());
    const closing = f.store.dispose();
    expect(f.store.dispose()).toBe(closing);
    void closing.then(() => { retired = true; });
    await tick();
    expect(readCancelled).toBe(true);
    expect(retired).toBe(false);
    delayedRead.resolve(saved(reading)); await read; await tick();
    expect(f.store.get(reading)?.record?.status).toBe('queued');
    expect(retired).toBe(false);
    delayedWrite.resolve(saved(writing)); await closing;
    expect(retired).toBe(true);
    expect(f.store.get(writing)?.record).toBeNull();
  });
});

it('retires session observations without cancelling or replaying the accepted write', async () => {
  const f=fixture(),id=crypto.randomUUID(),pending=deferred<ReturnType<typeof queued>>();
  f.setSend(()=>pending.promise);f.store.submit(id,intent());f.store.resetSession();
  expect(f.store.get(id)).toBeNull();expect(f.sends).toHaveLength(1);
  f.store.setConnected(true);pending.resolve(queued(id));await tick();await vi.advanceTimersByTimeAsync(10000);
  expect(f.store.get(id)).toBeNull();expect(f.reads).toEqual([]);expect(f.sends).toHaveLength(1);
});
