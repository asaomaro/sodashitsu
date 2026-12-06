import { describe, expect, it, vi } from 'vitest';
import { MachineRecovery, MachineTransport } from '../src/machine-scope';
import { machineScope } from '../src/machine-model';
import type { Socket } from '../src/client';

function id(n: number) { return `70000000-7000-4000-8000-${String(n).padStart(12, '0')}`; }
const scope = machineScope({
  scope_id: id(1), runtime_id: id(2), machine_id: id(3), profile_generation: id(4),
  connection_id: id(5), peer_instance_id: id(6), capabilities: ['workspace-v1', 'terminal-v1', 'files-read-v1'],
});

it('distinguishes a confirmed unsent effect and a lost result using the scope relay reply', async () => {
  const { Client } = await import('../src/client');
  const { domain } = await import('./fixtures');
  const current = socket();
  const emit = (value: unknown) => current.onmessage?.(new MessageEvent('message', { data: JSON.stringify(value) }));
  current.send = raw => queueMicrotask(() => emit({ id: JSON.parse(raw).id, result: domain() }));
  const observationScope = { ...scope, capabilities: [...scope.capabilities, 'work-read-v1', 'agent-observe-v1'] } as const;
  const fetcher = vi.fn<typeof fetch>();
  fetcher.mockResolvedValueOnce(Response.json({ authenticated: true }));
  const remote = new MachineTransport(observationScope, fetcher, () => current);
  const client = new Client({
    phase: () => {}, state: () => {}, status: () => {}, render: async () => false, notice: () => {},
  }, remote.environment);
  const fail = (status: number, code: string) => fetcher.mockResolvedValueOnce(Response.json({ error: { code } }, { status }));
  try {
    await client.start();
    emit({ event: 'welcome', connection_id: id(55) });
    await vi.waitFor(() => expect(client.phase).toBe('ready'));
    fail(503, 'machine_unavailable');
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'unavailable' });
    fail(502, 'machine_outcome_unknown');
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fail(502, 'machine_unavailable');
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(new Response('{"error":{"code":"machine_unavailable","code":"machine_unavailable"}}', {
      status: 503, headers: { 'Content-Type': 'application/json' },
    }));
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fail(409, 'machine_outcome_unknown');
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(new Response('<h1>Conflict</h1>', { status: 409, headers: { 'Content-Type': 'text/html' } }));
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fail(409, 'invalid_request');
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'conflict' });
    fetcher.mockResolvedValueOnce(Response.json({}, { status: 201 }));
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(Response.json({ workspace_id: id(71), tab_id: id(72), pane_id: id(73) }, { status: 202 }));
    await expect(client.create('/project', '/bin/sh')).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(Response.json({}));
    await expect(client.edit({ op: 'rename_pane', pane_id: id(71), label: 'renamed' })).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(Response.json({ removed: false }));
    await expect(client.remove(id(71))).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(new Response('{"removed":false,"removed":true}', {
      headers: { 'Content-Type': 'application/json' },
    }));
    await expect(client.remove(id(71))).rejects.toMatchObject({ code: 'outcome_unknown' });
    fetcher.mockResolvedValueOnce(Response.json({ started: false }));
    await expect(client.startPane(id(71))).rejects.toMatchObject({ code: 'outcome_unknown' });

    fail(503, 'machine_unavailable');
    await expect(client.fileScope(id(71))).rejects.toMatchObject({ code: 'unavailable' });
    fail(409, 'machine_changed');
    await expect(client.workInspect(id(71), 'codex')).rejects.toMatchObject({ code: 'stale_connection' });
    fail(429, 'machine_busy');
    await expect(client.agentObserve({ workspace_id: id(71), pane_id: id(72), run_id: id(73) })).rejects.toMatchObject({ code: 'agent_busy' });
    fail(429, 'rate_limit');
    await expect(client.fileScope(id(71))).rejects.toMatchObject({ code: 'file_busy' });
    fail(404, 'work_not_found');
    await expect(client.workInspect(id(71), 'codex')).rejects.toMatchObject({ code: 'work_not_found' });
    expect(fetcher.mock.calls.filter(([target]) => String(target).endsWith('/api/v1/workspaces'))).toHaveLength(9);
  } finally {
    client.dispose();
    remote.dispose();
  }
});
const socket = (): Socket => ({ readyState: 1, onmessage: null, onclose: null, onerror: null, send: vi.fn(), close: vi.fn() });

describe('remote workspace transport', () => {
  it('allows only the five Git POSTs when the current binding advertises Git reads', async () => {
    const paths = ['git-history', 'git-graph', 'git-status', 'git-commit-diff', 'git-worktree-diff'].map(name => `/api/v1/files/${name}`);
    const fetcher = vi.fn<typeof fetch>().mockResolvedValue(new Response('{}', { status: 409 }));
    const enabled = machineScope({ ...scope, capabilities: [...scope.capabilities, 'git-read-v1'] });
    const remote = new MachineTransport(enabled, fetcher, () => socket());
    for (const path of paths) {
      expect((await remote.environment.fetch(path, { method: 'POST' })).status).toBe(409);
      await expect(remote.environment.fetch(path)).rejects.toMatchObject({ code: 'unsupported' });
      await expect(remote.environment.fetch(`${path}?x=1`, { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    }
    await expect(remote.environment.fetch('/api/v1/files/git-other', { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    expect(fetcher).toHaveBeenCalledTimes(paths.length);
    expect(remote.rebind({ ...scope, connection_id: id(99) })).toBe(true);
    for (const path of paths) await expect(remote.environment.fetch(path, { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    await remote.environment.fetch('/api/v1/files/read', { method: 'POST' });
    expect(fetcher).toHaveBeenCalledTimes(paths.length + 1);
    remote.dispose();
  });

  it('routes allowed calls only inside the selected machine and refuses unsupported actions before fetch', async () => {
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => new Response('{}'));
    const connect = vi.fn(() => socket());
    const remote = new MachineTransport(scope, fetcher, connect);
    await remote.environment.fetch('/api/v1/state');
    await remote.environment.fetch('/api/v1/files/read', { method: 'POST' });
    await expect(remote.environment.fetch('/api/v1/files/save', { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    await expect(remote.environment.fetch('/api/v1/apps/catalog', { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    await expect(remote.environment.fetch('/api/v1/logout', { method: 'POST' })).rejects.toMatchObject({ code: 'unsupported' });
    await expect(remote.environment.fetch('/api/v1/panes/' + id(12) + '/status?x=1')).rejects.toMatchObject({ code: 'unsupported' });
    await expect(remote.environment.fetch('https://outside.example/api/v1/state')).rejects.toMatchObject({ code: 'unsupported' });
    expect(fetcher.mock.calls.map(([, init]) => new Headers(init?.headers).get('Soda-Machine-Connection-Id')))
      .toEqual([scope.connection_id, scope.connection_id]);
    expect(fetcher.mock.calls.map(([path]) => path)).toEqual([
      `/api/v1/machine-channels/${scope.scope_id}/api/v1/state`,
      `/api/v1/machine-channels/${scope.scope_id}/api/v1/files/read`,
    ]);
    remote.environment.socket();
    expect(connect).toHaveBeenCalledWith(`/api/v1/machine-channels/${scope.scope_id}/ws/${scope.connection_id}`);
    remote.dispose();
  });

  it('rotates a physical connection only in the same realm and aborts the old reads and socket', async () => {
    let finish: (response: Response) => void = () => { throw new Error('fetch not entered'); };
    const fetcher = vi.fn<typeof fetch>().mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const wire = socket();
    const transport = new MachineTransport(scope, fetcher, () => wire);
    expect(transport.capabilities).toEqual(scope.capabilities);
    expect(transport.rebind({ ...scope, capabilities: [...scope.capabilities, 'git-read-v1'] })).toBe(true);
    expect(transport.capabilities).toEqual(scope.capabilities);
    expect(transport.environment.socket()).toBe(wire);
    const read = transport.environment.fetch('/api/v1/state');
    const signal = fetcher.mock.calls[0]?.[1]?.signal;
    expect(transport.rebind({ ...scope, peer_instance_id: id(7) })).toBe(false);
    expect(transport.rebind({ ...scope, scope_id: id(8) })).toBe(false);
    expect(signal?.aborted).toBe(false);
    const updated = { ...scope, connection_id: id(9), capabilities: [...scope.capabilities, 'git-read-v1'] } as const;
    expect(transport.rebind(updated)).toBe(true);
    expect(transport.capabilities).toEqual(updated.capabilities);
    expect(signal?.aborted).toBe(true);
    expect(wire.close).toHaveBeenCalledTimes(1);
    finish(new Response('{}'));
    await expect(read).rejects.toMatchObject({ code: 'stale_connection' });
    transport.suspend();
    expect(transport.capabilities).toBeUndefined();
    await expect(transport.environment.fetch('/api/v1/state')).rejects.toMatchObject({ code: 'stale_connection' });
    expect(transport.rebind({ ...scope, connection_id: id(10) })).toBe(true);
    transport.dispose();
    expect(transport.rebind({ ...scope, connection_id: id(11) })).toBe(false);
  });
});

it('the root observer subscribes only on demand and has no workspace or terminal ownership', async () => {
  const { Client } = await import('../src/client');
  const received = vi.fn();
  const reset = vi.fn();
  const publish = vi.fn();
  const current = socket();
  const emit = (value: unknown) => current.onmessage?.(new MessageEvent('message', { data: JSON.stringify(value) }));
  const packet = { event: 'machines_changed', kind: 'catalog', catalog: null };
  const send = vi.fn((raw: string) => {
    const { id, method } = JSON.parse(raw) as { id: number; method: string };
    queueMicrotask(() => {
      emit({ id, result: method === 'machines_subscribe' ? { subscribed: true } : { unsubscribed: true } });
      emit(packet);
    });
  });
  current.send = send;
  const client = new Client({
    phase: () => {}, machineMonitor: true, machines: received, machinesReset: reset,
    state: publish, status: () => {}, render: async () => false, notice: () => {},
  }, {
    fetch: async () => Response.json({ authenticated: true }),
    socket: () => current, sleep: async () => {},
  });
  const settle = async () => { for (let i = 0; i < 80; i++) await Promise.resolve(); };
  try {
    await client.start();
    emit({ event: 'welcome', connection_id: id(55) });
    await settle();
    expect(client.phase).toBe('ready');
    expect(send).not.toHaveBeenCalled();
    expect(reset).not.toHaveBeenCalled();
    client.setMachineOverview(true);
    await settle();
    expect(received).toHaveBeenCalledExactlyOnceWith(packet);
    client.setMachineOverview(false);
    await settle();
    expect(received).toHaveBeenCalledTimes(1);
    expect(send.mock.calls.map(([raw]) => JSON.parse(raw).method)).toEqual(['machines_subscribe', 'machines_unsubscribe']);
    expect(publish).not.toHaveBeenCalled();
  } finally {
    client.dispose();
  }
});

it('invalidates a reader that finished after the same realm acquired a new physical binding', async () => {
  const { Client } = await import('../src/client');
  const { domain } = await import('./fixtures');
  const current = socket();
  const emit = (value: unknown) => current.onmessage?.(new MessageEvent('message', { data: JSON.stringify(value) }));
  current.send = raw => {
    const { id } = JSON.parse(raw);
    queueMicrotask(() => emit({ id, result: domain() }));
  };
  let stream!: ReadableStreamDefaultController<Uint8Array>;
  let bodyStarted!: () => void;
  const started = new Promise<void>(resolve => { bodyStarted = resolve; });
  const fetcher = vi.fn(async (path: unknown) => {
    if (String(path).endsWith('/session')) return Response.json({ authenticated: true });
    return new Response(new ReadableStream<Uint8Array>({
      start(controller) { stream = controller; },
      pull() { bodyStarted(); },
    }, { highWaterMark: 0 }), { status: 201, headers: { 'Content-Type': 'application/json' } });
  });
  const transport = new MachineTransport(scope, fetcher, () => current);
  const client = new Client({
    phase: () => {}, state: () => {}, status: () => {}, render: async () => false, notice: () => {},
  }, { ...transport.environment, sleep: async () => {} });
  try {
    await client.start();
    emit({ event: 'welcome', connection_id: id(56) });
    for (let i = 0; i < 80; i++) await Promise.resolve();
    expect(client.phase).toBe('ready');
    const write = client.create('/private', '/bin/sh');
    await Promise.race([started, write]);
    expect(transport.rebind({ ...scope, connection_id: id(57) })).toBe(true);
    stream.enqueue(new TextEncoder().encode(JSON.stringify({ workspace_id: id(8), tab_id: id(9), pane_id: id(10) })));
    stream.close();
    await expect(write).rejects.toMatchObject({ code: 'outcome_unknown' });
    expect(fetcher).toHaveBeenCalledTimes(2);
  } finally {
    client.dispose();
    transport.dispose();
  }
});

it.each(['rejected', 'invalid acknowledgement'])('stops authorization for a %s first root subscription and retries on a new socket', async outcome => {
  const { Client } = await import('../src/client');
  const reset = vi.fn(), receive = vi.fn();
  const sockets: Socket[] = [];
  let allowRetry!: () => void;
  const retry = new Promise<void>(resolve => { allowRetry = resolve; });
  const emit = (target: Socket, value: unknown) =>
    target.onmessage?.(new MessageEvent('message', { data: JSON.stringify(value) }));
  const client = new Client({
    phase: () => {}, state: () => {}, status: () => {}, render: async () => false, notice: () => {},
    machineMonitor: true, machines: receive, machinesReset: reset,
  }, {
    fetch: async () => Response.json({ authenticated: true }),
    socket: () => {
      const wire = socket();
      const first = sockets.length === 0;
      wire.send = raw => {
        const { id } = JSON.parse(raw);
        queueMicrotask(() => {
          if (first) {
            emit(wire, outcome === 'rejected'
              ? { id, error: { code: 'busy' } }
              : { id, result: { subscribed: false } });
          } else {
            emit(wire, { id, result: { subscribed: true } });
            emit(wire, { event: 'machines_changed', kind: 'catalog', catalog: null });
          }
        });
      };
      sockets.push(wire);
      return wire;
    },
    sleep: ms => ms === 80 ? Promise.resolve() : retry,
  });
  const settle = async () => { for (let i = 0; i < 80; i++) await Promise.resolve(); };
  try {
    client.setMachineOverview(true);
    await client.start();
    emit(sockets[0]!, { event: 'welcome', connection_id: id(62) });
    await settle();
    expect(client.phase).toBe('reconnecting');
    expect(reset).toHaveBeenCalledTimes(1);
    expect(receive).not.toHaveBeenCalled();
    allowRetry();
    await settle();
    emit(sockets[1]!, { event: 'welcome', connection_id: id(63) });
    await settle();
    expect(receive).toHaveBeenCalledTimes(1);
  } finally {
    client.dispose();
    allowRetry();
  }
});

it('rechecks the newest physical connection when an older recovery completes late', async () => {
  const attempted: string[] = [];
  let release!: () => void;
  const old = new Promise<void>(resolve => { release = resolve; });
  let advertised = id(71);
  let adopted: string | null = null;
  const recovery = new MachineRecovery(async () => {
    const connection = advertised;
    attempted.push(connection);
    if (connection === id(71)) await old;
    if (connection === advertised) adopted = connection;
  }, () => adopted !== advertised);
  const first = recovery.request();
  await Promise.resolve();
  expect(attempted).toEqual([id(71)]);
  advertised = id(72);
  expect(recovery.request()).toBe(first);
  advertised = id(73);
  expect(recovery.request()).toBe(first);
  release();
  await first;
  expect(attempted).toEqual([id(71), id(73)]);
  expect(adopted).toBe(id(73));
});

it('pins terminal download URL and does not relay info or open to SSH', async () => {
  const fetcher=vi.fn<typeof fetch>().mockResolvedValue(new Response('{}'));
  const enabled={...scope,capabilities:[...scope.capabilities,'terminal-file-download-v1']} as const;
  const remote=new MachineTransport(enabled,fetcher,()=>socket());
  const binding=remote.environment.binding!()!;
  expect(remote.environment.terminalFileSupported!(binding)).toBe(true);
  expect(remote.environment.terminalFileDownloadUrl!(binding,id(9))).toBe(`/api/v1/machine-channels/${scope.scope_id}/terminal-file-download/${scope.connection_id}/${id(9)}`);
  await remote.environment.fetch('/api/v1/terminal-files/resolve',{method:'POST'});
  await expect(remote.environment.fetch('/api/v1/terminal-files/info',{method:'POST'})).rejects.toMatchObject({code:'unsupported'});
  await expect(remote.environment.fetch('/api/v1/terminal-files/open',{method:'POST'})).rejects.toMatchObject({code:'unsupported'});
  expect(remote.rebind({...enabled,connection_id:id(99)})).toBe(true);
  expect(()=>remote.environment.terminalFileDownloadUrl!(binding,id(9))).toThrow();
  remote.dispose();
});
