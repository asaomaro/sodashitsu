import { describe, expect, it, vi } from 'vitest';
import { Client, type Environment, type Socket } from '../src/client';
import { OPERATOR_LAUNCH, OPERATOR_LIST, operatorJSON, operatorPage, operatorReceipt } from '../src/machine-operator';

function id(value: number): string {
  return `70000000-7000-4000-8000-${String(value).padStart(12, '0')}`;
}

const selection = { scope_id: id(1), connection_id: id(2), workspace_id: id(3) };
const reference = { operation_id: id(4), request_id: id(5) };
const row = { request_id: reference.request_id, workspace_id: selection.workspace_id,
  pane_id: id(6), instance_id: id(7), kind: 'codex', task_file: '.soda/説明.md', extension: 'fixture',
  state: 'pending', failure: null };
const page = { requests: [row], next_after_request_id: null };
const accepted = { ...reference, state: 'accepted' };

function fixture(scoped = false) {
  const wire: Socket = { readyState: 1, onmessage: null, onclose: null, onerror: null, send: vi.fn(), close: vi.fn() };
  const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(Response.json({ authenticated: true }));
  const binding = {};
  const environment: Environment = {
    fetch: fetcher, socket: () => wire, sleep: () => new Promise(() => {}),
    ...(scoped ? { binding: () => binding } : {}),
  };
  const client = new Client({ machineMonitor: true, phase: () => {}, state: () => {}, status: () => {},
    render: async () => false, notice: () => {} }, environment);
  return { client, fetcher, wire, async open() {
    await client.start();
    wire.onmessage?.(new MessageEvent('message', { data: JSON.stringify({ event: 'welcome', connection_id: id(9) }) }));
    await vi.waitFor(() => expect(client.phase).toBe('ready'));
  } };
}

describe('selected operator requests', () => {
  it('accepts the requested ascending page and correlates cursor and workspace', () => {
    const entries = [5, 8, 12, 16].map(value => ({ ...row, request_id: id(value) }));
    const value = { requests: entries, next_after_request_id: id(16) };
    expect(operatorPage(value, selection.workspace_id, id(4)).requests.map(item => item.request_id))
      .toEqual(entries.map(item => item.request_id));
    expect(() => operatorPage(value, selection.workspace_id, id(5))).toThrow();
    expect(() => operatorPage(value, id(91), undefined)).toThrow();
    expect(() => operatorPage({ ...value, next_after_request_id: id(17) }, selection.workspace_id, undefined)).toThrow();
    expect(() => operatorPage({ ...page, requests: [row, row] }, selection.workspace_id, undefined)).toThrow();
    expect(() => operatorPage({ ...page, requests: [{ ...row, task_file: '../escaped' }] }, selection.workspace_id, undefined)).toThrow();
    expect(() => operatorJSON('{"requests":[],"requests":[]}', 4096)).toThrow();
  });

  it('correlates both receipt IDs and enforces the terminal result fields', () => {
    expect(operatorReceipt(accepted, reference)).toEqual(accepted);
    expect(operatorReceipt({ ...reference, state: 'failed', failure: 'engine_unavailable' }, reference))
      .toEqual({ ...reference, state: 'failed', failure: 'engine_unavailable' });
    expect(() => operatorReceipt({ ...accepted, request_id: id(91) }, reference)).toThrow();
    expect(() => operatorReceipt({ ...accepted, claim: 'private' }, reference)).toThrow();
    expect(() => operatorReceipt({ ...reference, state: 'launched' }, reference)).toThrow();
    expect(() => operatorReceipt({ ...reference, state: 'failed', failure: 'unexpected' }, reference)).toThrow();
  });

  it('uses the root screen for both paths and queries an uncertain approval without replay', async () => {
    const f = fixture();
    try {
      await f.open();
      const generation = f.client.machineOperatorGeneration!;
      f.fetcher.mockResolvedValueOnce(Response.json(page));
      await expect(f.client.listMachineOperatorRequests(generation, selection)).resolves.toMatchObject({
        requests: [{ request_id: row.request_id, task_file: row.task_file }],
      });
      f.fetcher.mockRejectedValueOnce(new Error('response lost'));
      await expect(f.client.launchMachineOperator(generation, selection, reference)).rejects.toMatchObject({ code: 'outcome_unknown' });
      f.fetcher.mockResolvedValueOnce(Response.json(accepted));
      await expect(f.client.machineOperatorStatus(generation, reference)).resolves.toEqual(accepted);
      const calls = f.fetcher.mock.calls.slice(1);
      expect(calls.map(([path, options]) => [path, JSON.parse(String(options?.body)),
        new Headers(options?.headers).get('Soda-Connection-Id')])).toEqual([
        [OPERATOR_LIST, selection, id(9)],
        [OPERATOR_LAUNCH, { action: 'launch', ...selection, ...reference }, id(9)],
        [OPERATOR_LAUNCH, { action: 'status', operation_id: reference.operation_id }, id(9)],
      ]);
      f.wire.onclose?.({} as CloseEvent);
      expect(f.client.machineOperatorGeneration).toBeNull();
      await expect(f.client.machineOperatorStatus(generation, reference)).rejects.toMatchObject({ code: 'stale_connection' });
      expect(f.fetcher).toHaveBeenCalledTimes(4);
    } finally {
      f.client.dispose();
    }
  });

  it('rejects a scoped screen and classifies malformed approval results as uncertain', async () => {
    const remote = fixture(true), local = fixture();
    try {
      await remote.open();
      expect(remote.client.machineOperatorGeneration).toBeNull();
      await expect(remote.client.launchMachineOperator(0, selection, reference)).rejects.toMatchObject({ code: 'stale_connection' });
      expect(remote.fetcher).toHaveBeenCalledTimes(1);
      await local.open();
      const generation = local.client.machineOperatorGeneration!;
      local.fetcher.mockResolvedValueOnce(Response.json({ ...accepted, request_id: id(91) }, { status: 202 }));
      await expect(local.client.launchMachineOperator(generation, selection, reference)).rejects.toMatchObject({ code: 'outcome_unknown' });
      local.fetcher.mockResolvedValueOnce(Response.json({ error: { code: 'work_changed' } }, { status: 409 }));
      await expect(local.client.launchMachineOperator(generation, selection, reference)).rejects.toMatchObject({ code: 'work_changed' });
    } finally {
      remote.client.dispose();
      local.client.dispose();
    }
  });
});
