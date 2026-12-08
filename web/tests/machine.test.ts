import { describe, expect, it, vi } from 'vitest';
import { MachineClient } from '../src/machine-client';
import { machineCatalog, machineIntent, machinePacket, machineRecord, machineScope, type MachineRecord } from '../src/machine-model';

function id(n: number) { return `70000000-7000-4000-8000-${String(n).padStart(12, '0')}`; }
const [runtime, revision, machine, generation, connection, peer, scope, operation] =
  Array.from({ length: 8 }, (_, index) => id(index + 1)) as [string, string, string, string, string, string, string, string];
const row = {
  id: machine, label: '試験先', target: 'test', remote_state_dir: '/dev/test', enabled: true,
  profile_generation: generation, status: 'online', connection_id: connection, peer_instance_id: peer,
  error: null, last_response_ms: 8169,
};
const catalog = { runtime_id: runtime, revision, machines: [row] };
const grant = { scope_id: scope, runtime_id: runtime, machine_id: machine, profile_generation: generation,
  connection_id: connection, peer_instance_id: peer, capabilities: ['workspace-v1', 'terminal-v1'] };
const reference = { runtime_id: runtime, operation_id: operation };
const receipt = { ...reference, machine_id: machine, status: 'accepted', error: null,
  save_effect: 'none', cleanup_incomplete: false, cancel_allowed: true } satisfies MachineRecord;
const intent = () => machineIntent(machineCatalog(catalog), operation, { kind: 'rename', machine_id: machine, label: '次の名称' });
function response(value: unknown, status = 200, type = 'application/json') {
  return new Response(JSON.stringify(value), { status, headers: { 'content-type': type } });
}

describe('current machine contract', () => {
  it('requires exact current entries and rejects duplicate machine UUIDs', () => {
    expect(machineCatalog(catalog)).toEqual(catalog);
    expect(() => machineCatalog({ ...catalog, machines: [row, row] })).toThrow();
    expect(() => machineCatalog({ ...catalog, machines: [{ ...row, status: 'online', connection_id: null }] })).toThrow();
    expect(() => machineCatalog({ ...catalog, machines: [{ ...row, secret: 'unexpected' }] })).toThrow();
  });

  it('rejects impossible catalog identities and invalid native SSH addresses', () => {
    expect(() => machineCatalog({ ...catalog, revision: machine })).toThrow();
    expect(() => machineCatalog({ ...catalog, machines: [row, { ...row, id: id(91) }] })).toThrow();
    expect(() => machineCatalog({ ...catalog, machines: [row, { ...row, id: id(91), label: machine }] })).toThrow();
    for (const target of ['-host', 'host?query', 'ssh://example:65536', 'user@[::1]:22', 'ssh://[::::]']) {
      expect(() => machineCatalog({ ...catalog, machines: [{ ...row, target }] })).toThrow();
    }
    for (const target of ['dev_host', 'u@host', '2001:db8::1', 'ssh://u@[::1]:2222', 'ssh://u@host:22']) {
      expect(machineCatalog({ ...catalog, machines: [{ ...row, target }] }).machines[0]?.target).toBe(target);
    }
  });

  it('rejects absent or repeated native capability and mismatched receipt effects', () => {
    expect(machineScope(grant)).toEqual(grant);
    expect(machineScope({ ...grant, capabilities: [...grant.capabilities, 'git-read-v1'] }).capabilities).toContain('git-read-v1');
    expect(() => machineScope({ ...grant, capabilities: [...grant.capabilities, 'git-read-v2'] })).toThrow();
    expect(() => machineScope({ ...grant, capabilities: ['workspace-v1', 'workspace-v1'] })).toThrow();
    expect(machineRecord(receipt, reference, machine)).toEqual(receipt);
    expect(() => machineRecord({ ...receipt, operation_id: id(91) }, reference)).toThrow();
    expect(() => machineRecord({ ...receipt, save_effect: 'unknown' }, reference)).toThrow();
    expect(() => machineRecord({ ...receipt, machine_id: id(91) }, reference, machine)).toThrow();
  });

  it('opens the current full machine capability set and rejects unknown or repeated entries', async () => {
    // The current Rust control CAPABILITIES order, as returned by machine open.
    const capabilities = ['workspace-v1', 'terminal-v1', 'files-read-v1', 'work-read-v1',
      'agent-observe-v1', 'operator-requests-v1', 'pane-questions-v1', 'dropped-file-upload-v1',
      'terminal-file-download-v1', 'git-read-v1', 'desktop-view-v1', 'cdp-view-v1', 'graph-agent-v1', 'graph-approval-delegate-v1'];
    const offered = { ...grant, capabilities };
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(offered));
    await expect(new MachineClient(fetcher).open(runtime, machineCatalog(catalog).machines[0]!)).resolves.toEqual(offered);
    expect(() => machineScope({ ...offered, capabilities: [...capabilities.slice(0, -1), 'graph-agent-v2'] })).toThrow();
    expect(() => machineScope({ ...offered, capabilities: [...capabilities.slice(0, -1), 'git-read-v1'] })).toThrow();
  });

  it('opens a machine that advertises the operator request service', async () => {
    const offered = { ...grant, capabilities: [...grant.capabilities, 'files-read-v1',
      'work-read-v1', 'agent-observe-v1', 'operator-requests-v1', 'pane-questions-v1'] };
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(offered));
    const client = new MachineClient(fetcher);
    await expect(client.open(runtime, machineCatalog(catalog).machines[0]!)).resolves.toEqual(offered);
  });

  it('rejects duplicated machine packet members and malformed summary rows', () => {
    const frame = { event: 'machines_changed', kind: 'catalog', catalog };
    expect(machinePacket(frame, JSON.stringify(frame))).toEqual(frame);
    const duplicate = JSON.stringify(frame).replace('"catalog":{', '"catalog":null,"catalog":{');
    expect(() => machinePacket(JSON.parse(duplicate), duplicate)).toThrow();
    const empty = { event: 'machines_changed', kind: 'summary', machine_id: machine, profile_generation: generation,
      connection_id: connection, peer_instance_id: peer, summary: { version: 1, workspaces: [], truncated: false } };
    expect(machinePacket(empty, JSON.stringify(empty))).toEqual(empty);
    const invalid = { ...empty, summary: { ...empty.summary, workspaces: [{
      workspace_id: id(90), label: 'workspace', label_truncated: false, tab_count: 2, pane_count: 1,
    }] } };
    expect(() => machinePacket(invalid, JSON.stringify(invalid))).toThrow();
  });
});

describe('root management transport', () => {
  it('only accepts the expected peer, generation, runtime and physical connection when opening a scope', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(grant))
      .mockResolvedValueOnce(response({ ...grant, peer_instance_id: id(91) }))
      .mockResolvedValueOnce(response({ ...grant, runtime_id: id(92) }))
      .mockResolvedValueOnce(response({ ...grant, connection_id: id(93) }));
    const client = new MachineClient(fetcher);
    const selected = machineCatalog(catalog).machines[0]!;
    await expect(client.open(runtime, selected)).resolves.toEqual(grant);
    for (let index = 0; index < 3; index++) {
      await expect(client.open(runtime, selected)).rejects.toMatchObject({ code: 'machine_changed' });
    }
    const [url, request] = fetcher.mock.calls[0]!;
    expect(url).toBe('/api/v1/machines/open');
    expect(request).toMatchObject({ credentials: 'same-origin', redirect: 'error', method: 'POST' });
    expect(JSON.parse(String(request?.body))).toEqual({ machine_id: machine, expected_generation: generation });
  });

  it('keeps the original receipt for an unconfirmed mutation and queries without replaying', async () => {
    const fetcher = vi.fn<typeof fetch>().mockRejectedValueOnce(new Error('transport lost'))
      .mockResolvedValueOnce(response(receipt))
      .mockResolvedValueOnce(response({ error: { code: 'machine_changed' } }, 409))
      .mockResolvedValueOnce(response({ error: { code: 'machine_changed' }, extra: true }, 409));
    const client = new MachineClient(fetcher);
    const submitted = intent();
    await expect(client.change(submitted)).rejects.toMatchObject({ code: 'machine_outcome_unknown', reference });
    await expect(client.status(reference)).resolves.toEqual(receipt);
    await expect(client.cancel(reference)).rejects.toMatchObject({ code: 'machine_changed', reference: null });
    await expect(client.cancel(reference)).rejects.toMatchObject({ code: 'machine_outcome_unknown', reference });
    expect(fetcher.mock.calls.map(([url]) => url)).toEqual([
      '/api/v1/machines/change', '/api/v1/machines/operation', '/api/v1/machines/cancel', '/api/v1/machines/cancel',
    ]);
    expect(JSON.parse(String(fetcher.mock.calls[0]![1]?.body))).toEqual(submitted);
  });

  it('rejects escape expansion before sending and treats a native 413 as a confirmed rejection', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response({ error: { code: 'input_limit' } }, 413));
    const client = new MachineClient(fetcher);
    const expanded = machineIntent(machineCatalog(catalog), id(90), {
      kind: 'add', label: 'escaped path', target: 'test', remote_state_dir: '/' + '\\'.repeat(4095),
    });
    await expect(client.change(expanded)).rejects.toMatchObject({ code: 'input_limit', reference: null });
    expect(fetcher).not.toHaveBeenCalled();
    await expect(client.change(intent())).rejects.toMatchObject({ code: 'input_limit', reference: null });
    expect(fetcher).toHaveBeenCalledTimes(1);
  });

  it('correlates a known machine ID on both operation observation and cancellation', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(response({ ...receipt, machine_id: id(92) }))
      .mockResolvedValueOnce(response({ ...receipt, machine_id: id(92) }))
      .mockResolvedValueOnce(response(receipt));
    const client = new MachineClient(fetcher);
    await expect(client.status(receipt, { machine })).rejects.toMatchObject({ code: 'machine_unavailable' });
    await expect(client.cancel(receipt, { machine })).rejects.toMatchObject({ code: 'machine_outcome_unknown', reference });
    await expect(client.status(reference)).resolves.toEqual(receipt);
    expect(JSON.parse(String(fetcher.mock.calls[0]![1]?.body))).toEqual(reference);
  });

  it('treats a successful HTTP response with the wrong media type or receipt as unconfirmed', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(response(receipt, 202, 'text/plain'))
      .mockResolvedValueOnce(response({ ...receipt, machine_id: id(92) }, 202));
    const client = new MachineClient(fetcher);
    for (let index = 0; index < 2; index++) {
      await expect(client.change(intent())).rejects.toMatchObject({ code: 'machine_outcome_unknown', reference });
    }
    expect(fetcher).toHaveBeenCalledTimes(2);
  });
});
