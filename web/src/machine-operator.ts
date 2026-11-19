import { appJSON } from './apps';
import { object, ProtocolError, text, uuid, type UUID } from './protocol';

export const OPERATOR_LIST = '/api/v1/work/machine-extension-operator-requests';
export const OPERATOR_LAUNCH = '/api/v1/work/machine-operator-launch';
export const OPERATOR_PAGE_BYTES = 64 * 1024;
export const OPERATOR_RECEIPT_BYTES = 4 * 1024;

const PAGE_SIZE = 4;
const CONTROLS = /[\u0000-\u001f\u007f-\u009f]/u;
const failures = ['engine_unavailable', 'project_changed', 'cancelled', 'save_failed',
  'spawn_failed', 'capacity', 'internal'] as const;

export interface OperatorSelection {
  readonly scope_id: UUID;
  readonly connection_id: UUID;
  readonly workspace_id: UUID;
}

export interface OperatorRequest {
  readonly request_id: UUID;
  readonly pane_id: UUID;
  readonly instance_id: UUID;
  readonly kind: 'claude' | 'codex';
  readonly task_file: string;
  readonly extension: string;
  readonly state: 'pending' | 'rejected';
}

export interface OperatorPage {
  readonly requests: readonly OperatorRequest[];
  readonly next_after_request_id: UUID | null;
}

export interface OperatorReference {
  readonly operation_id: UUID;
  readonly request_id: UUID;
}

export interface OperatorLocation {
  readonly workspace_id: UUID;
  readonly tab_id: UUID;
  readonly pane_id: UUID;
  readonly run_id: UUID;
}

export type OperatorFailure = typeof failures[number];
export type OperatorReceipt = OperatorReference & (
  { readonly state: 'accepted' | 'starting' | 'unknown' }
  | { readonly state: 'launched'; readonly location: OperatorLocation }
  | { readonly state: 'failed'; readonly failure: OperatorFailure }
);

export function operatorJSON(raw: string, maximum: number): unknown {
  return appJSON(raw, maximum, 5, 64);
}

export function operatorSelection(value: OperatorSelection): OperatorSelection {
  return { scope_id: uuid(value.scope_id), connection_id: uuid(value.connection_id),
    workspace_id: uuid(value.workspace_id) };
}

export function operatorReference(value: OperatorReference): OperatorReference {
  return { operation_id: uuid(value.operation_id), request_id: uuid(value.request_id) };
}

function label(value: unknown, maximum: number): string {
  const result = text(value, maximum);
  if (!result || CONTROLS.test(result)) throw new ProtocolError();
  return result;
}

function taskPath(value: unknown): string {
  const path = label(value, 4096);
  const parts = path.split('/');
  if (/[\\:]/.test(path) || parts.length > 64 || parts.some(part => !part || part === '.' || part === '..')) {
    throw new ProtocolError();
  }
  return path;
}

export function operatorPage(value: unknown, workspace: UUID, after: UUID | undefined): OperatorPage {
  const page = object(value, ['requests', 'next_after_request_id']);
  if (!Array.isArray(page.requests) || page.requests.length > PAGE_SIZE) throw new ProtocolError();
  let previous = after;
  const requests = page.requests.map((entry: unknown): OperatorRequest => {
    const row = object(entry, ['request_id', 'workspace_id', 'pane_id', 'instance_id',
      'kind', 'task_file', 'extension', 'state', 'failure']);
    const id = uuid(row.request_id);
    if ((previous !== undefined && id <= previous) || uuid(row.workspace_id) !== workspace ||
        (row.kind !== 'claude' && row.kind !== 'codex') ||
        (row.state !== 'pending' && row.state !== 'rejected') || row.failure !== null) {
      throw new ProtocolError();
    }
    previous = id;
    return { request_id: id, pane_id: uuid(row.pane_id), instance_id: uuid(row.instance_id),
      kind: row.kind, task_file: taskPath(row.task_file), extension: label(row.extension, 256), state: row.state };
  });
  const next = page.next_after_request_id === null ? null : uuid(page.next_after_request_id);
  if (next !== null && (requests.length !== PAGE_SIZE || next !== previous)) throw new ProtocolError();
  return { requests, next_after_request_id: next };
}

export function operatorReceipt(value: unknown, expected: OperatorReference): OperatorReceipt {
  const state = (value as { state?: unknown } | null)?.state;
  const fields = ['operation_id', 'request_id', 'state'];
  if (state === 'launched') fields.push('location');
  if (state === 'failed') fields.push('failure');
  const receipt = object(value, fields);
  const operation_id = uuid(receipt.operation_id), request_id = uuid(receipt.request_id);
  if (operation_id !== expected.operation_id || request_id !== expected.request_id) throw new ProtocolError();
  const reference = { operation_id, request_id };
  switch (state) {
    case 'accepted': case 'starting': case 'unknown':
      return { ...reference, state };
    case 'launched': {
      const location = object(receipt.location, ['workspace_id', 'tab_id', 'pane_id', 'run_id']);
      return { ...reference, state, location: { workspace_id: uuid(location.workspace_id),
        tab_id: uuid(location.tab_id), pane_id: uuid(location.pane_id), run_id: uuid(location.run_id) } };
    }
    case 'failed': {
      const failure = failures.find(reason => reason === receipt.failure);
      if (!failure) throw new ProtocolError();
      return { ...reference, state, failure };
    }
    default:
      throw new ProtocolError();
  }
}
