import { describe, expect, it, vi } from 'vitest';
import { LoginHttpError, type Client } from '../src/client';
import { nativeConnection } from './native-connection';
import type { Snapshot } from '../src/protocol';
import { domain, W } from '../tests/fixtures';

describe('native candidate connection', () => {
  it('authenticates without starting and starts once for concurrent connect calls', async () => {
    let finish!: () => void;
    const start = vi.fn(() => new Promise<void>(resolve => { finish = resolve; }));
    const authenticate = vi.fn(async () => {});
    const port = nativeConnection({ authenticate, start } as unknown as Client);
    expect(await port.login('token')).toEqual({ ok: true });
    expect(authenticate).toHaveBeenCalledWith('token', undefined);
    expect(start).not.toHaveBeenCalled();
    port.connect(); port.connect();
    expect(start).toHaveBeenCalledTimes(1);
    finish();
  });

  it('passes additional login methods and reports HTTP and retry information', async () => {
    const authenticate = vi.fn(async () => {});
    const port = nativeConnection({ authenticate } as unknown as Client);
    expect(await port.login('code', 'otp')).toEqual({ ok: true });
    expect(authenticate).toHaveBeenCalledWith('code', 'otp');
    authenticate.mockRejectedValueOnce(new LoginHttpError(429, '17'));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'rate_limited', retryAfterSeconds: 17 });
    authenticate.mockRejectedValueOnce(new LoginHttpError(401, null));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'bad_token' });
    authenticate.mockRejectedValueOnce(new LoginHttpError(503, null));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'http_error', status: 503 });
    await expect(port.request('machine.list', {})).rejects.toThrow('Not connected');
  });

  it('updates active ownership on an unchanged view and resizes a later-painted pane', async () => {
    const limits = { min_columns: 2, max_columns: 200, max_rows: 100, visible_cells: 10000,
      allocated_cells: 1000000, scrollback: 1000 };
    const frame = (pane: string) => ({ header: { pane_id: pane, run_id: `run-${pane}`,
      cols: 80, rows: 24, limits } } as Snapshot);
    const frames = new Map([['a', frame('a')]]);
    const statuses = new Map([['a', { status: 'running', run_id: 'run-a' }], ['b', { status: 'running', run_id: 'run-b' }]]);
    const show = vi.fn(async () => {}), resize = vi.fn(async () => {});
    const client = { view: show, resize, statuses, connectionId: 'connection', canResize: () => true } as unknown as Client;
    let active = 'a';
    const port = nativeConnection(client, { active: () => active, frame: pane => frames.get(pane) });
    const payload = { workspaceId: 'workspace', tabId: 'tab', visible: [
      { paneId: 'a', cols: 80, rows: 24, pixelWidth: 800, pixelHeight: 480 },
      { paneId: 'b', cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 },
    ] };
    await port.request('client.view', payload);
    expect(resize).not.toHaveBeenCalled();
    frames.set('b', frame('b'));
    active = 'b';
    await port.request('client.view', payload);
    expect(show).toHaveBeenLastCalledWith(['a', 'b'], 'b');
    expect(resize).toHaveBeenCalledWith('b', 'run-b', 100, 30, 1000, 600);
  });
  it('stops resizing while mobile fit is disabled and requests a fresh measurement when enabled', async () => {
    const frame = { header: { pane_id: 'a', run_id: 'run-a', cols: 80, rows: 24,
      limits: { min_columns: 2, max_columns: 200, max_rows: 100, visible_cells: 10000, allocated_cells: 1000000, scrollback: 1000 } } } as Snapshot;
    const resize = vi.fn(async () => {}), refresh = vi.fn(), suppressed = vi.fn(async (_value: boolean) => {});
    const client = { view: vi.fn(async () => {}), resize, statuses: new Map([['a', { status: 'running', run_id: 'run-a' }]]),
      connectionId: 'connection', canResize: () => true } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'a', frame: () => frame, onFitChanged: refresh, onFitSuppressed: suppressed });
    const payload = { workspaceId: 'workspace', tabId: 'tab', visible: [{ paneId: 'a', cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 }] };
    await port.request('client.fit', { enabled: false });
    expect(suppressed).toHaveBeenLastCalledWith(true);
    await port.request('client.view', payload);
    expect(resize).not.toHaveBeenCalled();
    await port.request('client.fit', { enabled: true });
    expect(suppressed).toHaveBeenLastCalledWith(false);
    expect(refresh).toHaveBeenCalledTimes(1);
    await port.request('client.view', payload);
    expect(resize).toHaveBeenCalledWith('a', 'run-a', 100, 30, 1000, 600);
  });
  it('uses the native preview revision for one create and never retries an unknown outcome', async () => {
    const connection = { id: W, current: () => true }, state = domain();
    const worktree = vi.fn(async (request: {op:string}) => {
      if(request.op==='preview')return {status:'previewed',workspace_id:W,branch:'topic',path:'/tmp/topic',revision:'r1'};
      throw new Error('outcome unknown');
    });
    const port = nativeConnection({state,transferConnection:()=>connection,worktree} as unknown as Client);
    await expect(port.request('worktree.create',{workspaceId:W,branch:'topic'})).rejects.toThrow('outcome unknown');
    expect(worktree).toHaveBeenCalledTimes(2);
    expect(worktree.mock.calls[1]?.[0]).toEqual({op:'create',workspace_id:W,branch:'topic',expected_revision:'r1'});
  });
});
