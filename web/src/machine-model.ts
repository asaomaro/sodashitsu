import { appJSON } from './apps';
import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export const MACHINE_CATALOG_BYTES = 128 * 1024;
export const MACHINE_SUMMARY_BYTES = 32 * 1024;
export const MACHINE_RECORD_BYTES = 32 * 1024;
export const MACHINE_SCOPE_BYTES = 4096;

const phases = ['disabled', 'waiting', 'connecting', 'online', 'backoff', 'pausing', 'paused', 'stopping', 'stopped'] as const;
const connectionErrors = ['ssh_spawn_failed', 'bridge_rejected', 'cleanup_incomplete', 'connection_unavailable'] as const;
const operationStates = ['accepted', 'checking', 'saving', 'publishing', 'succeeded', 'failed', 'cancelled', 'unknown'] as const;
const operationErrors = ['invalid', 'changed', 'busy', 'unavailable', 'expired', 'unauthorized', 'save_unknown', 'cleanup_incomplete'] as const;
const effects = ['none', 'replaced', 'unknown'] as const;
export const machineCapabilities = ['workspace-v1', 'terminal-v1', 'files-read-v1', 'work-read-v1',
  'agent-observe-v1', 'operator-requests-v1', 'pane-questions-v1', 'dropped-file-upload-v1',
  'terminal-file-download-v1', 'git-read-v1', 'desktop-view-v1', 'cdp-view-v1', 'graph-agent-v1',
  'graph-approval-delegate-v1'] as const;
export type MachineCapability = typeof machineCapabilities[number];
export type MachinePhase = typeof phases[number];
export type MachineStatus = typeof operationStates[number];

export interface MachineRow {
  readonly id: UUID;
  readonly label: string;
  readonly target: string;
  readonly remote_state_dir: string;
  readonly enabled: boolean;
  readonly profile_generation: UUID;
  readonly status: MachinePhase;
  readonly connection_id: UUID | null;
  readonly peer_instance_id: UUID | null;
  readonly error: typeof connectionErrors[number] | null;
  readonly last_response_ms: number | null;
}
export interface MachineCatalog {
  readonly runtime_id: UUID;
  readonly revision: UUID;
  readonly machines: readonly MachineRow[];
}
export interface MachineScope {
  readonly scope_id: UUID;
  readonly runtime_id: UUID;
  readonly machine_id: UUID;
  readonly profile_generation: UUID;
  readonly connection_id: UUID;
  readonly peer_instance_id: UUID;
  readonly capabilities: readonly MachineCapability[];
}
export interface MachineWorkspace {
  readonly workspace_id: UUID;
  readonly label: string;
  readonly label_truncated: boolean;
  readonly tab_count: number;
  readonly pane_count: number;
}
export interface MachineSummary {
  readonly version: 1;
  readonly workspaces: readonly MachineWorkspace[];
  readonly truncated: boolean;
}
export type MachinePacket =
  | { event: 'machines_changed'; kind: 'catalog'; catalog: MachineCatalog | null }
  | { event: 'machines_changed'; kind: 'summary'; machine_id: UUID; profile_generation: UUID; connection_id: UUID; peer_instance_id: UUID; summary: MachineSummary };
export interface MachineReference { readonly runtime_id: UUID; readonly operation_id: UUID }
export interface MachineRecord extends MachineReference {
  readonly machine_id: UUID | null;
  readonly status: MachineStatus;
  readonly error: typeof operationErrors[number] | null;
  readonly save_effect: typeof effects[number];
  readonly cleanup_incomplete: boolean;
  readonly cancel_allowed: boolean;
}
interface Details { readonly label: string; readonly target: string; readonly remote_state_dir: string }
export type MachineChange = ({ kind: 'add' } & Details)
  | ({ kind: 'replace'; machine_id: UUID } & Details)
  | { kind: 'rename'; machine_id: UUID; label: string }
  | { kind: 'enable' | 'disable' | 'reconnect' | 'remove'; machine_id: UUID };
export interface MachineIntent extends MachineReference { readonly expected_revision: UUID; readonly change: MachineChange }

const fail = (): never => { throw new ProtocolError(); };
const bool = (v: unknown): boolean => typeof v === 'boolean' ? v : fail();
const choice = <T extends string>(v: unknown, values: readonly T[]): T =>
  typeof v === 'string' && values.includes(v as T) ? v as T : fail();
const nullable = <T>(v: unknown, read: (value: unknown) => T): T | null => v === null ? null : read(v);
const controls = /[\u0000-\u001f\u007f-\u009f]/u;
const array = (v: unknown, maximum: number): unknown[] =>
  Array.isArray(v) && v.length <= maximum ? v : fail();

const atom = (value: string) => /^[A-Za-z0-9_.][A-Za-z0-9_.-]*$/.test(value) && value !== '.' && value !== '..';

function ipv6(value: string): boolean {
  if (!/^[0-9a-f:.]+$/i.test(value)) return false;
  try { return new URL(`http://[${value}]/`).hostname.startsWith('['); } catch { return false; }
}

function sshTarget(input: unknown): string {
  const value = text(input, 512);
  const uri = value.startsWith('ssh://');
  const address = uri ? value.slice(6) : value;
  const parts = address.split('@');
  if (parts.length > 2 || (parts.length === 2 && !atom(parts[0]!))) fail();
  const host = parts.at(-1)!;
  const port = (value: string) => /^[0-9]+$/.test(value) && Number(value) >= 1 && Number(value) <= 65535;
  if (host.startsWith('[')) {
    const bracketed = /^\[([^\]]+)\](?::([0-9]+))?$/.exec(host);
    if (!bracketed || !ipv6(bracketed[1]!) || (bracketed[2] !== undefined && (!uri || !port(bracketed[2])))) fail();
  } else if (uri) {
    const [hostname, suffix, extra] = host.split(':');
    if (extra !== undefined || !atom(hostname!) || (suffix !== undefined && !port(suffix))) fail();
  } else if (!atom(host) && !ipv6(host)) fail();
  return value;
}

function details(o: Record<string, unknown>): Details {
  const label = machineLabel(o.label);
  const target = sshTarget(o.target);
  const remote_state_dir = text(o.remote_state_dir, 4096);
  if (!remote_state_dir.startsWith('/') || controls.test(remote_state_dir)) fail();
  return { label, target, remote_state_dir };
}

function machineLabel(value: unknown): string {
  const label = text(value, 128);
  if (!label || controls.test(label) || label.toLowerCase() === 'local') fail();
  return label;
}

function machineRow(value: unknown): MachineRow {
  const o = object(value, ['id', 'label', 'target', 'remote_state_dir', 'enabled', 'profile_generation',
    'status', 'connection_id', 'peer_instance_id', 'error', 'last_response_ms']);
  const id = uuid(o.id);
  const profile = details(o);
  if (profile.label === id) fail();
  const status = choice(o.status, phases);
  const connection_id = nullable(o.connection_id, uuid);
  const peer_instance_id = nullable(o.peer_instance_id, uuid);
  const last_response_ms = nullable(o.last_response_ms, value => integer(value, 0, Number.MAX_SAFE_INTEGER));
  const error = nullable(o.error, value => choice(value, connectionErrors));
  const enabled = bool(o.enabled);
  const online = status === 'online';
  if ((connection_id !== null) !== online || (peer_instance_id !== null) !== online
    || (last_response_ms !== null && !online) || (error !== null) !== (status === 'backoff')
    || (online && !enabled)) fail();
  return Object.freeze({ id, ...profile, status, enabled, profile_generation: uuid(o.profile_generation),
    connection_id, peer_instance_id, error, last_response_ms });
}

export function machineCatalog(value: unknown): MachineCatalog {
  const o = object(value, ['runtime_id', 'revision', 'machines']);
  const revision = uuid(o.revision);
  const machines = array(o.machines, 32).map(machineRow);
  const ids = new Set(machines.map(row => row.id));
  const labels = new Set(machines.map(row => row.label));
  if (ids.size !== machines.length || labels.size !== machines.length || ids.has(revision)
    || machines.some(row => ids.has(row.label))) fail();
  return Object.freeze({ runtime_id: uuid(o.runtime_id), revision, machines: Object.freeze(machines) });
}

export function machineScope(value: unknown): MachineScope {
  const o = object(value, ['scope_id', 'runtime_id', 'machine_id', 'profile_generation',
    'connection_id', 'peer_instance_id', 'capabilities']);
  const capabilities = array(o.capabilities, machineCapabilities.length).map(value => choice(value, machineCapabilities));
  if (new Set(capabilities).size !== capabilities.length
    || !capabilities.includes('workspace-v1') || !capabilities.includes('terminal-v1')) fail();
  return Object.freeze({ scope_id: uuid(o.scope_id), runtime_id: uuid(o.runtime_id), machine_id: uuid(o.machine_id),
    profile_generation: uuid(o.profile_generation), connection_id: uuid(o.connection_id),
    peer_instance_id: uuid(o.peer_instance_id), capabilities: Object.freeze(capabilities) });
}

export function scopeMatches(scope: MachineScope, runtime: UUID, row: MachineRow): boolean {
  return row.status === 'online' && row.enabled && scope.runtime_id === runtime && scope.machine_id === row.id
    && scope.profile_generation === row.profile_generation && scope.connection_id === row.connection_id
    && scope.peer_instance_id === row.peer_instance_id;
}

function machineSummary(value: unknown): MachineSummary {
  const o = object(value, ['version', 'workspaces', 'truncated']);
  integer(o.version, 1, 1);
  const workspaces = array(o.workspaces, 64).map(value => {
    const w = object(value, ['workspace_id', 'label', 'label_truncated', 'tab_count', 'pane_count']);
    const label = text(w.label, 256), label_truncated = bool(w.label_truncated);
    if (label_truncated && new TextEncoder().encode(label).length < 253) fail();
    const tab_count = integer(w.tab_count, 1, 64), pane_count = integer(w.pane_count, tab_count, 64);
    return Object.freeze({ workspace_id: uuid(w.workspace_id), label, label_truncated, tab_count, pane_count });
  });
  if (new Set(workspaces.map(row => row.workspace_id)).size !== workspaces.length) fail();
  return Object.freeze({ version: 1, workspaces: Object.freeze(workspaces), truncated: bool(o.truncated) });
}

export function machinePacket(parsed: unknown, raw: string): MachinePacket | null {
  const head = parsed as { event?: unknown; kind?: unknown } | null;
  if (head?.event !== 'machines_changed') return null;
  const type = choice(head.kind, ['summary', 'catalog']);
  if (type === 'catalog') {
    const o = object(machineJSON(raw, MACHINE_CATALOG_BYTES + 512), ['event', 'kind', 'catalog']);
    return { event: 'machines_changed', kind: type, catalog: nullable(o.catalog, machineCatalog) };
  }
  const o = object(machineJSON(raw, MACHINE_SUMMARY_BYTES + 512),
    ['event', 'kind', 'machine_id', 'profile_generation', 'connection_id', 'peer_instance_id', 'summary']);
  return { event: 'machines_changed', kind: type, machine_id: uuid(o.machine_id), profile_generation: uuid(o.profile_generation),
    connection_id: uuid(o.connection_id), peer_instance_id: uuid(o.peer_instance_id), summary: machineSummary(o.summary) };
}

export function machineReference(value: MachineReference): MachineReference {
  const o = object(value, ['runtime_id', 'operation_id']);
  const runtime_id = uuid(o.runtime_id), operation_id = uuid(o.operation_id);
  if (runtime_id === operation_id) fail();
  return Object.freeze({ runtime_id, operation_id });
}

export function machineRecord(value: unknown, reference: MachineReference, expectedMachine?: UUID): MachineRecord {
  const o = object(value, ['runtime_id', 'operation_id', 'machine_id', 'status', 'error', 'save_effect',
    'cleanup_incomplete', 'cancel_allowed']);
  if (uuid(o.runtime_id) !== reference.runtime_id || uuid(o.operation_id) !== reference.operation_id) fail();
  const machine_id = nullable(o.machine_id, uuid);
  if (machine_id === reference.runtime_id || machine_id === reference.operation_id
    || (expectedMachine !== undefined && machine_id !== expectedMachine)) fail();
  const status = choice(o.status, operationStates);
  const error = nullable(o.error, v => choice(v, operationErrors));
  const save_effect = choice(o.save_effect, effects);
  const cleanup_incomplete = bool(o.cleanup_incomplete), cancel_allowed = bool(o.cancel_allowed);
  const cancellable = status === 'accepted' || status === 'checking';
  if (cancellable !== cancel_allowed || (status !== 'unknown' && cleanup_incomplete)) fail();
  if (status === 'unknown') {
    if (!error) fail();
  } else if (status === 'failed') {
    if (!error || save_effect !== 'none') fail();
  } else if (status === 'publishing' || status === 'succeeded') {
    if (error || save_effect === 'unknown') fail();
  } else if (error || save_effect !== 'none') fail();
  return Object.freeze({ ...reference, machine_id, status, error, save_effect, cleanup_incomplete, cancel_allowed });
}

export function machineIntent(catalog: MachineCatalog, operation: UUID, input: MachineChange): MachineIntent {
  const reference = machineReference({ runtime_id: catalog.runtime_id, operation_id: operation });
  const expected_revision = uuid(catalog.revision);
  if (expected_revision === reference.runtime_id || expected_revision === reference.operation_id) fail();
  const id = input.kind === 'add' ? null : uuid(input.machine_id);
  if (id && (!catalog.machines.some(row => row.id === id) || [reference.runtime_id, reference.operation_id, expected_revision].includes(id))) fail();
  let change: MachineChange;
  switch (input.kind) {
    case 'add': change = { kind: 'add', ...details(object(input, ['kind', 'label', 'target', 'remote_state_dir'])) }; break;
    case 'replace':
      change = { kind: 'replace', machine_id: id!, ...details(object(input, ['kind', 'machine_id', 'label', 'target', 'remote_state_dir'])) };
      if (change.label === id) fail();
      break;
    case 'rename':
      change = { kind: 'rename', machine_id: id!, label: machineLabel(object(input, ['kind', 'machine_id', 'label']).label) };
      if (change.label === id) fail();
      break;
    case 'enable': case 'disable': case 'reconnect': case 'remove':
      object(input, ['kind', 'machine_id']); change = { kind: input.kind, machine_id: id! }; break;
    default: return fail();
  }
  return Object.freeze({ ...reference, expected_revision, change: Object.freeze(change) });
}

export function machineJSON(raw: string, maximum: number): unknown {
  return appJSON(raw, maximum, 6, 1024);
}
