import { describe, expect, it } from 'vitest';
import { ProtocolError } from '../src/protocol';
import { displayAck, displayAction, displayCapabilities, displayFrame, displayFrameReply, displayIntent, displayKey, displayMetadata,
  displayMutationBody, displayOperation, displayOperationSettled, displayPacket, displayPanes, displayPreferences, displaySubscribe, sameDisplay } from '../src/displays';

const P = '11111111-1111-4111-8111-111111111111', I = '22222222-2222-4222-8222-222222222222', V = '33333333-3333-4333-8333-333333333333';
const S = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const target = { pane_id: P, id: I, version: V };
const metadata = () => ({ ...target, name: 'status', owner: { run_id: S, extension_id: 'example', scope: 'user' }, kind: 'panel', format: 'html', title: '状態', size: 320, collapsed: false, expires_at_ms: null });
const preferences = () => ({ schema_version: 1, version: V, script_html_enabled: false });
const changed = () => ({ event: 'displays_changed', subscription: S, message_id: I, epoch: V, displays: [metadata()] });
const packet = (value: unknown) => displayPacket(value, new TextEncoder().encode(JSON.stringify(value)).length);
const record = () => ({ operation_id: I, status: 'queued', effect: 'none', cleanup_incomplete: false, error: null, result: null });
describe('current display wire', () => {
  it('retains current UUID/owner/metadata and 80 Unicode scalars; band has its own bounds', () => {
    expect(displayMetadata(metadata())).toEqual(metadata());
    expect(displayMetadata({ ...metadata(), title: '🙂'.repeat(80) }).title).toHaveLength(160);
    expect(displayMetadata({ ...metadata(), kind: 'band', size: 24, format: 'text', expires_at_ms: 1700000000000 }).size).toBe(24);
    expect(displayKey(target)).toBe(`${P}/${I}/${V}`); expect(sameDisplay(target, { ...target })).toBe(true);
    expect(sameDisplay(target, { ...target, version: S })).toBe(false);
  });
  it('accepts only placement belonging to its display kind', () => {
    for (const dock of ['right', 'left', 'top', 'bottom', 'float']) expect(displayMetadata({ ...metadata(), dock }).dock).toBe(dock);
    for (const edge of ['top', 'bottom']) expect(displayMetadata({ ...metadata(), kind: 'band', size: 32, edge }).edge).toBe(edge);
    for (const patch of [{ dock: null }, { dock: 'center' }, { edge: 'top' }, { kind: 'band', size: 32, dock: 'left' }, { kind: 'band', size: 32, edge: null }, { kind: 'band', size: 32, edge: 'left' }])
      expect(() => displayMetadata({ ...metadata(), ...patch })).toThrow(ProtocolError);
  });
  it('identifies a pane run author without accepting extension fields or privileges', () => {
    const pane = { ...metadata(), owner: { run_id: S, scope: 'pane' } };
    expect(packet({ ...changed(), displays: [pane] })).toMatchObject({ displays: [pane] });
    expect(displayMetadata(pane)).toEqual(pane);
    for (const owner of [
      { ...pane.owner, extension_id: 'forged' },
      { ...pane.owner, capability: 'forged' },
      { ...pane.owner, scope: 'project' },
      { scope: 'pane' },
    ]) {
      expect(() => displayMetadata({ ...pane, owner })).toThrow(ProtocolError);
    }
  });
  it.each([
    { title: '🙂'.repeat(81) }, { title: 'a'.repeat(81) }, { title: 'a\n' }, { title: '\u061c' }, { title: '\u200e' }, { title: '\u200f' },
    { title: '\u2028' }, { title: '\u2029' }, { title: '\u202a' }, { title: '\u202b' }, { title: '\u202c' }, { title: '\u202d' }, { title: '\u202e' },
    { title: '\u2066' }, { title: '\u2067' }, { title: '\u2068' }, { title: '\u2069' },
    { size: 159 }, { size: 801 }, { kind: 'band', size: 97 }, { format: 'unknown' }, { name: '' }, { name: 'a b' }, { name: 'x'.repeat(33) },
    { collapsed: 1 }, { content: 'must not be metadata' }, { expires_at_ms: Number.MAX_SAFE_INTEGER + 1 },
    { id: '00000000-0000-0000-0000-000000000000' }, { owner: { run_id: S.toUpperCase(), extension_id: 'example', scope: 'user' } },
    { owner: { run_id: S, extension_id: 'e\n', scope: 'user' } }, { owner: { run_id: S, extension_id: 'example', scope: 'project', credential: 'forbidden' } },
  ])('rejects malformed or unsafe metadata %j', patch => expect(() => displayMetadata({ ...metadata(), ...patch })).toThrow(ProtocolError));
  it('keeps the exact native integer JSON encoded and applies metadata/data wire budgets separately', () => {
    expect(packet(changed())).toEqual(changed());
    const value = { event: 'display_message', subscription: S, message_id: I, ...target, data_json: '{"min":-9223372036854775808,"max":18446744073709551615}' };
    expect(packet(value)).toEqual(value);
    expect(displayPacket({ event: 'terminal_begin' }, 1024 * 1024)).toBeNull();
    expect(() => displayPacket(changed(), 128 * 1024 + 1)).toThrow(ProtocolError);
    expect(() => displayPacket(value, 256 * 1024 + 1)).toThrow(ProtocolError);
    expect(() => packet({ ...value, data_json: ' '.repeat(65537) })).toThrow(ProtocolError);
    expect(() => packet({ ...value, data_json: { max: 1 } })).toThrow(ProtocolError);
    expect(() => packet({ ...changed(), displays: [metadata(), { ...metadata(), pane_id: S }] })).toThrow(ProtocolError);
    expect(() => packet({ ...changed(), displays: Array(65).fill(metadata()) })).toThrow(ProtocolError);
    expect(() => packet({ ...changed(), author_data: 'forbidden' })).toThrow(ProtocolError);
    expect(() => packet({ ...changed(), epoch: 1 })).toThrow(ProtocolError);
  });
  it('checks resource subscription/frame/ACK shapes and never substitutes a new subscription', () => {
    const caps = { panel: true, band: true, actions: true, script_html: false, collapse: true };
    expect(displayCapabilities(caps)).toEqual(caps); expect(displayPanes([P])).toEqual([P]); expect(displayPanes([])).toEqual([]);
    expect(displaySubscribe({ subscription: S })).toBe(S); expect(displayFrameReply({ registered: false })).toBe(false);
    expect(displayFrame(S, target, 'ready')).toEqual({ subscription: S, ...target, state: 'ready' });
    expect(displayAck(S, I)).toEqual({ subscription: S, message_id: I });
    for (const value of [{ ...caps, scriptHtml: true }, { ...caps, actions: 1 }, {}]) expect(() => displayCapabilities(value)).toThrow(ProtocolError);
    for (const panes of [[P, P], Array(65).fill(P), ['pane-1']]) expect(() => displayPanes(panes)).toThrow(ProtocolError);
    expect(() => displaySubscribe({ subscription: S, registered: true })).toThrow(ProtocolError);
    expect(() => displayFrameReply({ registered: 1 })).toThrow(ProtocolError);
  });
  it('creates native REST envelopes with caller-known IDs and literal string fields, without kind/target wrapper aliases', () => {
    const data = JSON.parse('{"__proto__":"safe","name":"value"}');
    const intent = displayIntent({ kind: 'action', target, action: 'save', data });
    expect(JSON.parse(displayMutationBody(S, intent))).toEqual({ operation_id: S, ...target, action: 'save', data });
    expect(JSON.parse(displayMutationBody(S, { kind: 'settings', version: V, script_html_enabled: true }))).toEqual({ operation_id: S, version: V, script_html_enabled: true });
    expect(JSON.parse(displayMutationBody(S, { kind: 'dismiss', target }))).toEqual({ operation_id: S, ...target });
    expect(JSON.parse(displayMutationBody(S, { kind: 'report', target, reason: 'focus_steal' }))).toEqual({ operation_id: S, ...target, reason: 'focus_steal' });
    expect(() => displayAction({ action: 'save', data: { a: 1 } })).toThrow(ProtocolError);
    expect(() => displayAction({ action: 'save', data: { a: '界'.repeat(2800) } })).toThrow(ProtocolError);
    expect(() => displayIntent({ kind: 'report', target, reason: 'author text' })).toThrow(ProtocolError);
    expect(() => displayIntent({ kind: 'settings', version: V, scriptEnabled: true })).toThrow(ProtocolError);
  });
});
describe('current preferences and actual operation effects', () => {
  it('requires schema/version/current bool with no old aliases/default reader', () => {
    expect(displayPreferences(preferences())).toEqual(preferences());
    for (const patch of [{ schema_version: 0 }, { schema_version: 2 }, { version: 'old' }, { script_html_enabled: 'false' }, { scriptEnabled: false }]) expect(() => displayPreferences({ ...preferences(), ...patch })).toThrow(ProtocolError);
    expect(() => displayPreferences({ schema_version: 1, version: V })).toThrow(ProtocolError);
  });
  it('distinguishes queued, running, interrupted unknown, and actual completed unknown/cleanup effects', () => {
    expect(displayOperationSettled(displayOperation(record(), 'settings'))).toBe(false);
    expect(displayOperationSettled(displayOperation({ ...record(), status: 'running', effect: 'unknown' }, 'settings'))).toBe(false);
    expect(displayOperationSettled(displayOperation({ ...record(), status: 'uncertain', effect: 'unknown' }, 'settings'))).toBe(false);
    const finished = { ...record(), status: 'uncertain', effect: 'applied', cleanup_incomplete: true, error: 'persistence_failed', result: { preferences: { ...preferences(), version: S, script_html_enabled: true }, changed: true } };
    expect(displayOperation(finished, 'settings')).toEqual(finished); expect(displayOperationSettled(displayOperation(finished, 'settings'))).toBe(true);
    const unknown = { ...finished, effect: 'unknown', result: { preferences: preferences(), changed: false } };
    expect(displayOperation(unknown, 'settings')).toEqual(unknown);
    expect(displayOperation({ ...record(), status: 'rejected', error: 'busy' }, 'action').effect).toBe('none');
    expect(displayOperation({ ...record(), status: 'rejected', error: 'conflict', result: { preferences: preferences(), changed: false } }, 'settings').status).toBe('rejected');
  });
  it('matches enqueued/applied results to the remembered operation kind and preserves no-op success', () => {
    const action = { ...record(), status: 'succeeded', effect: 'enqueued', result: { enqueued: true } };
    expect(displayOperation(action, 'action')).toEqual(action);
    const close = { ...record(), status: 'succeeded', effect: 'applied', result: { closed: true } };
    expect(displayOperation(close, 'dismiss')).toEqual(close); expect(displayOperation(close, 'report')).toEqual(close);
    expect(() => displayOperation(close, 'action')).toThrow(ProtocolError); expect(() => displayOperation(action, 'report')).toThrow(ProtocolError);
    const noOp = { ...record(), status: 'succeeded', result: { preferences: preferences(), changed: false } };
    expect(displayOperation(noOp, 'settings')).toEqual(noOp);
  });
  it.each([
    { status: 'timed_out' }, { effect: 'replaced' }, { error: 'private detail' }, { status: 'queued', effect: 'unknown' },
    { status: 'running', effect: 'none' }, { status: 'uncertain', effect: 'none' }, { status: 'rejected' },
    { status: 'succeeded', effect: 'applied', result: { preferences: preferences(), changed: false } },
    { status: 'succeeded', result: { preferences: preferences(), changed: false }, cleanup_incomplete: true },
    { status: 'succeeded', result: null }, { intent: { private: 'not exposed' } },
  ])('rejects inconsistent/unknown operation records %j', patch => expect(() => displayOperation({ ...record(), ...patch }, 'settings')).toThrow(ProtocolError));
});
