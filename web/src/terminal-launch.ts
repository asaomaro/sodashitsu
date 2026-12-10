import { object, ProtocolError, text, uuid, type UUID } from './protocol';

export type LaunchIntent = { kind: 'create_workspace' } | { kind: 'add_tab'; workspace_id: UUID } |
  { kind: 'split_pane'; pane_id: UUID; direction: 'right' | 'down'; ratio: number };
export type LaunchCwd = { policy: 'follow'; source: { pane_id: UUID; run_id: UUID | null; running: boolean } | null } |
  { policy: 'home' | 'current' } | { policy: 'path'; path: string };
export interface LaunchReply { workspace_id: UUID; tab_id: UUID; pane_id: UUID; split_id: UUID | null; cwd_fallback: boolean }

export function launchBody(intent: LaunchIntent, cwd: LaunchCwd): string {
  if (intent.kind === 'add_tab') uuid(intent.workspace_id);
  if (intent.kind === 'split_pane') {
    uuid(intent.pane_id);
    if (!Number.isFinite(intent.ratio) || intent.ratio <= 0 || intent.ratio >= 1) throw new ProtocolError();
  }
  if (cwd.policy === 'path' && (text(cwd.path, 4096).includes('\0'))) throw new ProtocolError();
  if (cwd.policy === 'follow') {
    if (intent.kind === 'split_pane' && !cwd.source) throw new ProtocolError();
    if (cwd.source) {
      uuid(cwd.source.pane_id); if (cwd.source.run_id !== null) uuid(cwd.source.run_id);
      if (cwd.source.running && cwd.source.run_id === null) throw new ProtocolError();
    }
  }
  return JSON.stringify({ intent, cwd });
}

export function launchReply(value: unknown, intent: LaunchIntent): LaunchReply {
  const o = object(value, ['workspace_id', 'tab_id', 'pane_id', 'split_id', 'cwd_fallback']);
  const workspace_id = uuid(o.workspace_id), tab_id = uuid(o.tab_id), pane_id = uuid(o.pane_id);
  const split_id = o.split_id === null ? null : uuid(o.split_id);
  if (typeof o.cwd_fallback !== 'boolean' || new Set([workspace_id, tab_id, pane_id]).size !== 3 ||
      (intent.kind === 'split_pane') !== (split_id !== null) ||
      split_id !== null && [workspace_id, tab_id, pane_id, intent.kind === 'split_pane' ? intent.pane_id : ''].includes(split_id) ||
      intent.kind === 'add_tab' && workspace_id !== intent.workspace_id ||
      intent.kind === 'split_pane' && pane_id === intent.pane_id) throw new ProtocolError();
  return { workspace_id, tab_id, pane_id, split_id, cwd_fallback: o.cwd_fallback };
}
