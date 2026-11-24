import { object, ProtocolError, text, uuid, type UUID } from './protocol';

export interface ForkPane {
  workspace_id: UUID;
  pane_id: UUID;
  run_id: UUID;
}

export interface ForkOperation {
  operation_id: UUID;
  child: ForkPane;
}

const unavailableReasons = [
  'no_session_id', 'bad_session_id', 'wrong_engine', 'no_agent', 'reported_agent_changed',
  'unsupported_shell', 'working_directory_unavailable', 'executable_unavailable',
] as const;
const failureReasons = [
  'detection_timeout', 'readiness_timeout', 'agent_changed', 'wrong_engine',
  'child_changed', 'authentication_lost', 'capacity', 'server_stopping',
] as const;

export type ForkUnavailableReason = typeof unavailableReasons[number];
export type ForkFailureReason = typeof failureReasons[number];
type Unavailable = { status: 'unavailable'; reason: ForkUnavailableReason };

export type ForkPreview = { status: 'available'; session_head: string; preview_id: UUID } | Unavailable;
export type ForkLaunch = Unavailable
  | (ForkOperation & { status: 'launched' | 'shell_not_ready' })
  | { status: 'cancelled' | 'outcome_unknown'; operation_id: UUID; child: ForkPane | null };
export type ForkProgress = { status: 'detecting' | 'detected' | 'awaiting_input' | 'ready' }
  | { status: 'failed'; reason: ForkFailureReason };

export function forkPane(value: unknown): ForkPane {
  const row = object(value, ['workspace_id', 'pane_id', 'run_id']);
  const pane = { workspace_id: uuid(row.workspace_id), pane_id: uuid(row.pane_id), run_id: uuid(row.run_id) };
  if (new Set(Object.values(pane)).size !== 3) throw new ProtocolError();
  return pane;
}

export function sameForkPane(left: ForkPane, right: ForkPane): boolean {
  return left.workspace_id === right.workspace_id && left.pane_id === right.pane_id && left.run_id === right.run_id;
}

function statusOf(value: unknown): unknown {
  return (value as { status?: unknown } | null)?.status;
}

function reasonOf<T extends string>(value: unknown, allowed: readonly T[]): T {
  const reason = allowed.find(item => item === value);
  if (reason === undefined) throw new ProtocolError();
  return reason;
}

function unavailable(value: unknown): Unavailable {
  const { reason } = object(value, ['status', 'reason']);
  return { status: 'unavailable', reason: reasonOf(reason, unavailableReasons) };
}

export function forkPreview(value: unknown): ForkPreview {
  switch (statusOf(value)) {
    case 'unavailable': return unavailable(value);
    case 'available': {
      const row = object(value, ['status', 'session_head', 'preview_id']);
      const session_head = text(row.session_head, 8);
      if (!/^[0-9a-f]{8}$/.test(session_head)) throw new ProtocolError();
      return { status: 'available', session_head, preview_id: uuid(row.preview_id) };
    }
    default: throw new ProtocolError();
  }
}

export function forkLaunch(value: unknown, origin: ForkPane): ForkLaunch {
  const status = statusOf(value);
  if (status === 'unavailable') return unavailable(value);
  const row = object(value, ['status', 'operation_id', 'child']);
  const operation_id = uuid(row.operation_id);
  const child = row.child === null ? null : forkPane(row.child);
  const ids = [origin.workspace_id, origin.pane_id, origin.run_id, operation_id];
  if (child) {
    if (child.workspace_id !== origin.workspace_id) throw new ProtocolError();
    ids.push(child.pane_id, child.run_id);
  }
  if (new Set(ids).size !== ids.length) throw new ProtocolError();
  if (status === 'cancelled' || status === 'outcome_unknown') return { status, operation_id, child };
  if (child && (status === 'launched' || status === 'shell_not_ready')) return { status, operation_id, child };
  throw new ProtocolError();
}

export function forkProgress(value: unknown, expected: ForkOperation): ForkProgress {
  const status = statusOf(value);
  const fields = ['status', 'operation_id', 'child'];
  const row = object(value, status === 'failed' ? [...fields, 'reason'] : fields);
  if (uuid(row.operation_id) !== expected.operation_id || !sameForkPane(forkPane(row.child), expected.child)) {
    throw new ProtocolError();
  }
  switch (status) {
    case 'detecting':
    case 'detected':
    case 'awaiting_input':
    case 'ready': return { status };
    case 'failed': return { status, reason: reasonOf(row.reason, failureReasons) };
    default: throw new ProtocolError();
  }
}
