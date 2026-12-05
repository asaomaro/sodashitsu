import type { ConnectionPort, LoginResult } from '@sodashitsu/client-core';
import type { MethodName, ParamsOf, ResultOf } from '@sodashitsu/protocol';
import { Client, OperationError } from '../src/client';
import type { Snapshot } from '../src/protocol';
import { resizeForFrame } from './native-resize';

export interface NativeViewFacts {
  active(): string | null;
  frame(pane: string): Snapshot | undefined;
  onReady?(): void;
}

/** Candidate adapter. Unconnected operations fail rather than reporting success. */
export function nativeConnection(client: Client, view?: NativeViewFacts): ConnectionPort {
  let starting: Promise<void> | null = null;
  let viewing: Promise<void> = Promise.resolve();
  let viewRevision = 0;
  async function request<M extends MethodName>(method: M, params: ParamsOf<M>): Promise<ResultOf<M>> {
    if (view && method === 'client.view') {
      const input = params as ParamsOf<'client.view'>;
      const panes = input.visible.map(item => item.paneId);
      const selected = view.active();
      const revision = ++viewRevision;
      viewing = client.view(panes, selected && panes.includes(selected) ? selected : null);
      await viewing;
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      view.onReady?.();
      for (const item of input.visible) {
        const frame = view.frame(item.paneId), status = client.statuses.get(item.paneId);
        if (!frame || !status?.run_id || status.run_id !== frame.header.run_id || !client.canResize(item.paneId, status.run_id)) continue;
        const size = resizeForFrame(item, frame);
        if (!size || size[0] === frame.header.cols && size[1] === frame.header.rows) continue;
        if (revision !== viewRevision) throw new OperationError('stale_connection');
        await client.resize(item.paneId, status.run_id, ...size);
      }
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      return {} as ResultOf<M>;
    }
    if (view && method === 'pane.subscribe') {
      const { paneId } = params as ParamsOf<'pane.subscribe'>;
      const revision = viewRevision, connection = client.connectionId;
      await viewing;
      const frame = view.frame(paneId), status = client.statuses.get(paneId);
      if (!connection || client.connectionId !== connection || revision !== viewRevision ||
          !frame || status?.status !== 'running' || status.run_id !== frame.header.run_id)
        throw new OperationError('stale_connection');
      return { cols: frame.header.cols, rows: frame.header.rows } as ResultOf<M>;
    }
    throw new Error(`Not connected to native operation: ${method}`);
  }
  return {
    async login(token, method): Promise<LoginResult> {
      if (method && method !== 'token') return { ok: false, reason: 'http_error', status: 501 };
      try {
        await client.authenticate(token);
        return { ok: true };
      } catch (error) {
        if (error instanceof OperationError) {
          if (error.code === 'unauthorized') return { ok: false, reason: 'bad_token' };
          if (error.code === 'forbidden') return { ok: false, reason: 'origin_rejected' };
          if (error.code === 'busy') return { ok: false, reason: 'rate_limited', retryAfterSeconds: null };
        }
        return { ok: false, reason: 'network_error' };
      }
    },
    connect() {
      if (starting) return;
      starting = client.start().catch(error => client.report(error)).finally(() => { starting = null; });
    },
    logout: () => client.logout(),
    request,
    sendInput(pane, value) {
      try { client.input(pane, typeof value === 'string' ? new TextEncoder().encode(value) : value); }
      catch (error) { client.report(error); }
    },
  };
}
