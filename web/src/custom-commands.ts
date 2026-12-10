import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export type CommandDimension = number | `${number}%`;
export interface CommandInfo { id: string; type: 'shell' | 'pane' | 'popup'; description?: string; width?: CommandDimension; height?: CommandDimension }
export interface CommandCatalog { revision: UUID; commands: CommandInfo[]; problem: string | null; warning: string | null }
export type CommandResult = { kind: 'shell' } | { kind: 'pane_finished' } |
  { kind: 'pane'; workspace_id: UUID; tab_id: UUID; pane_id: UUID; run_id: UUID } |
  { kind: 'popup'; launch_id: UUID; pane_id: UUID; run_id: UUID; cols: number; rows: number };
const dimension = (value: unknown): CommandDimension => {
  if (typeof value === 'number') return integer(value, 1, 1000);
  if (typeof value === 'string' && /^(?:[1-9]|[1-9]\d|100)%$/.test(value)) return value as `${number}%`;
  throw new ProtocolError();
};
export function commandCatalog(value: unknown): CommandCatalog {
  const row = object(value, ['revision', 'commands', 'problem', 'warning']);
  if (!Array.isArray(row.commands) || row.commands.length > 100) throw new ProtocolError();
  const ids = new Set<string>();
  const commands = row.commands.map(value => {
    if (!value || typeof value !== 'object' || Array.isArray(value)) throw new ProtocolError();
    const v = value as Record<string, unknown>;
    if (Object.keys(v).some(k => !['id', 'type', 'description', 'width', 'height'].includes(k))) throw new ProtocolError();
    const id = text(v.id, 64);
    if (!/^[a-z0-9][a-z0-9_-]{0,63}$/.test(id) || ids.has(id) || !['shell','pane','popup'].includes(String(v.type))) throw new ProtocolError();
    ids.add(id);
    const type = v.type as CommandInfo['type'];
    if (type !== 'popup' && (v.width !== undefined || v.height !== undefined)) throw new ProtocolError();
    return { id, type, ...(v.description === undefined ? {} : { description: text(v.description, 200) }),
      ...(v.width === undefined ? {} : { width: dimension(v.width) }), ...(v.height === undefined ? {} : { height: dimension(v.height) }) };
  });
  return { revision: uuid(row.revision), commands, problem: row.problem === null ? null : text(row.problem, 1024), warning: row.warning === null ? null : text(row.warning, 1024) };
}
export function commandResult(value: unknown): CommandResult {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new ProtocolError();
  const v = value as Record<string, unknown>;
  if (v.kind === 'shell') { object(v, ['kind']); return { kind: 'shell' }; }
  if (v.kind === 'pane_finished') { object(v, ['kind']); return { kind: 'pane_finished' }; }
  if (v.kind === 'pane') { object(v, ['kind','workspace_id','tab_id','pane_id','run_id']); return { kind:'pane', workspace_id:uuid(v.workspace_id),tab_id:uuid(v.tab_id),pane_id:uuid(v.pane_id),run_id:uuid(v.run_id) }; }
  if (v.kind === 'popup') { object(v, ['kind','launch_id','pane_id','run_id','cols','rows']); return {kind:'popup',launch_id:uuid(v.launch_id),pane_id:uuid(v.pane_id),run_id:uuid(v.run_id),cols:integer(v.cols,2,500),rows:integer(v.rows,2,500)}; }
  throw new ProtocolError();
}
