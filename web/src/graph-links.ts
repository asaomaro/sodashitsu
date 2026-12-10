import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export const graphLinkLimits = {
  links: 512,
  promptBytes: 8 * 1024,
  lines: 500,
  executions: 100,
} as const;

export type GraphRule =
  | { kind: 'trigger'; on: 'done' | 'blocked'; prompt: string; output_lines: number | null; when_busy: 'wait' | 'skip' }
  | { kind: 'supervise' }
  | { kind: 'approval'; mode: 'notify' | 'delegate'; output_lines: number };

export type GraphLinkKind = GraphRule['kind'];

/** UI endpoints use UUID for local and machine:pane for remote. */
export type GraphEndpoint = string;
export type GraphWireEndpoint = UUID | {machine_id:UUID;pane_id:UUID};
export function graphEndpoint(value:unknown):GraphEndpoint {
  if (typeof value==='string') return uuid(value);
  const remote=object(value,['machine_id','pane_id']);return `${uuid(remote.machine_id)}:${uuid(remote.pane_id)}`;
}
export function graphWireEndpoint(value:GraphEndpoint):GraphWireEndpoint {
  const parts=value.split(':');if(parts.length===1)return uuid(parts[0]);
  if(parts.length!==2)throw new ProtocolError();
  return {machine_id:uuid(parts[0]),pane_id:uuid(parts[1])};
}
export interface GraphLinkConfig {
  rule: GraphRule;
  limit: number;
}

export interface GraphLink extends GraphLinkConfig {
  id: UUID;
  from: GraphEndpoint;
  to: GraphEndpoint;
  paused: boolean;
  used: number;
  user_paused: boolean;
  limit_reached: boolean;
}

export interface GraphLinks {
  revision: number;
  paused: boolean;
  links: GraphLink[];
  remote_nodes?: {key:GraphEndpoint;x:number;y:number}[];
}

export type GraphLinkOperation =
  | ({ op: 'add'; from: GraphWireEndpoint; to: GraphWireEndpoint } & GraphLinkConfig)
  | ({ op: 'edit'; id: UUID } & GraphLinkConfig)
  | { op: 'remove'; id: UUID }
  | { op: 'pause_link'; id: UUID; paused: boolean }
  | { op: 'pause_all'; paused: boolean }
  | { op: 'move_node'; pane_id: UUID; x: number; y: number }
  | { op: 'clear_position'; pane_id: UUID }
  | { op:'add_node'|'move_remote_node';key:GraphWireEndpoint;x:number;y:number }
  | { op:'remove_node';key:GraphWireEndpoint }
  | { op:'rekey_node';key:GraphWireEndpoint;new_key:GraphWireEndpoint };

export interface GraphLinkPatch {
  base_revision: number;
  operations: readonly GraphLinkOperation[];
}

export const graphLinkKindName: Record<GraphLinkKind, string> = {
  trigger: 'トリガ',
  supervise: '監督',
  approval: '承認の代理',
};

export function defaultGraphRule<K extends GraphLinkKind>(kind: K): Extract<GraphRule, {kind: K}>;
export function defaultGraphRule(kind: GraphLinkKind): GraphRule {
  switch (kind) {
    case 'trigger':
      return {
        kind,
        on: 'done',
        prompt: '次の結果を確認して、続きの作業をしてください。\n\n{output}',
        output_lines: 80,
        when_busy: 'wait',
      };
    case 'supervise':
      return { kind };
    case 'approval':
      return { kind, mode: 'notify', output_lines: 40 };
  }
}

function boolean(value: unknown): boolean {
  if (typeof value !== 'boolean') throw new ProtocolError();
  return value;
}

function emptyPrompt(prompt: string): boolean {
  return prompt.split('{output}').every(part => /^\p{White_Space}*$/u.test(part));
}

function rule(value: unknown): GraphRule {
  if (value === null || typeof value !== 'object') throw new ProtocolError();
  const kind = (value as Record<string, unknown>).kind;
  switch (kind) {
    case 'trigger': {
      const { on, prompt: input, output_lines, when_busy } =
        object(value, ['kind', 'on', 'prompt', 'output_lines', 'when_busy']);
      if ((on !== 'done' && on !== 'blocked') || (when_busy !== 'wait' && when_busy !== 'skip')) {
        throw new ProtocolError();
      }
      const prompt = text(input, graphLinkLimits.promptBytes);
      const lines = output_lines === null ? null : integer(output_lines, 1, graphLinkLimits.lines);
      if (lines === null && emptyPrompt(prompt)) {
        throw new ProtocolError();
      }
      return { kind, on, prompt, output_lines: lines, when_busy };
    }
    case 'supervise':
      object(value, ['kind']);
      return { kind };
    case 'approval': {
      const { mode, output_lines } = object(value, ['kind', 'mode', 'output_lines']);
      if (mode !== 'notify' && mode !== 'delegate') throw new ProtocolError();
      return { kind, mode, output_lines: integer(output_lines, 1, graphLinkLimits.lines) };
    }
    default:
      throw new ProtocolError();
  }
}

export function graphLinkConfig(value: unknown): GraphLinkConfig {
  const fields = object(value, ['rule', 'limit']);
  return { rule: rule(fields.rule), limit: integer(fields.limit, 1, graphLinkLimits.executions) };
}

export function graphLinks(value: unknown): GraphLinks {
  const hasRemote=!!value && typeof value==='object' && Object.hasOwn(value,'remote_nodes');
  const packet = object(value, hasRemote ? ['revision','paused','links','remote_nodes'] : ['revision','paused','links']);
  const rawNodes=hasRemote?packet.remote_nodes:[];
  if(!Array.isArray(rawNodes)||rawNodes.length>64)throw new ProtocolError();
  const seenNodes=new Set<string>();
  const remote_nodes=rawNodes.map(raw=>{
    const row=object(raw,['key','x','y']);const key=graphEndpoint(row.key);
    if(!key.includes(':')||seenNodes.has(key)||typeof row.x!=='number'||typeof row.y!=='number'||!Number.isFinite(row.x)||!Number.isFinite(row.y)||Math.abs(row.x)>1_000_000||Math.abs(row.y)>1_000_000)throw new ProtocolError();
    seenNodes.add(key);return {key,x:row.x,y:row.y};
  });
  if (!Array.isArray(packet.links) || packet.links.length > graphLinkLimits.links) throw new ProtocolError();
  const ids = new Set<UUID>();
  const directions = new Set<string>();
  const roles = new Set<string>();
  const links = packet.links.map((raw): GraphLink => {
    const fields = object(raw, ['id', 'from', 'to', 'rule', 'limit', 'paused', 'used', 'user_paused', 'limit_reached']);
    const id = uuid(fields.id), from = graphEndpoint(fields.from), to = graphEndpoint(fields.to);
    const config = graphLinkConfig({ rule: fields.rule, limit: fields.limit });
    const direction = [from, to, config.rule.kind].join('/');
    const role = [from, config.rule.kind].join('/');
    if (from === to || ids.has(id) || directions.has(direction) || config.rule.kind !== 'trigger' && roles.has(role)) {
      throw new ProtocolError();
    }
    ids.add(id);
    directions.add(direction);
    roles.add(role);
    const used=integer(fields.used,0,graphLinkLimits.executions), paused=boolean(fields.paused), user_paused=boolean(fields.user_paused), limit_reached=boolean(fields.limit_reached);
    if (limit_reached !== (used >= config.limit) || paused !== (user_paused || limit_reached)) throw new ProtocolError();
    return { id, from, to, ...config, paused, used, user_paused, limit_reached };
  });
  return { revision: integer(packet.revision, 0, Number.MAX_SAFE_INTEGER), paused: boolean(packet.paused), links, ...(hasRemote?{remote_nodes}:{}) };
}

export type GraphLinkField = 'kind' | 'limit' | 'on' | 'prompt' | 'output_lines' | 'when_busy' | 'mode';
export interface GraphLinkConflict {
  field: GraphLinkField;
  latest: string | number | null;
}

type Merge =
  | { kind: 'unchanged' }
  | { kind: 'conflict'; fields: GraphLinkConflict[] }
  | { kind: 'edit'; config: GraphLinkConfig };

export function mergeGraphLink(base: GraphLinkConfig, edit: GraphLinkConfig, latest: GraphLinkConfig): Merge {
  const fields: GraphLinkConflict[] = [];
  let changed = false;
  function merge<T extends string | number | null>(field: GraphLinkField, first: T, draft: T, current: T): T {
    if (draft === first || draft === current) return current;
    if (current !== first) {
      fields.push({ field, latest: current });
      return current;
    }
    changed = true;
    return draft;
  }

  const a = base.rule, b = edit.rule, c = latest.rule;
  if (a.kind !== b.kind || a.kind !== c.kind) return { kind: 'conflict', fields: [{ field: 'kind', latest: c.kind }] };
  const limit = merge('limit', base.limit, edit.limit, latest.limit);
  let result: GraphRule = c;
  if (a.kind === 'trigger' && b.kind === 'trigger' && c.kind === 'trigger') {
    const combined: Extract<GraphRule, { kind: 'trigger' }> = {
      kind: 'trigger',
      on: merge('on', a.on, b.on, c.on),
      prompt: merge('prompt', a.prompt, b.prompt, c.prompt),
      output_lines: merge('output_lines', a.output_lines, b.output_lines, c.output_lines),
      when_busy: merge('when_busy', a.when_busy, b.when_busy, c.when_busy),
    };
    if (!fields.length && combined.output_lines === null && emptyPrompt(combined.prompt)) {
      fields.push({ field: 'prompt', latest: c.prompt }, { field: 'output_lines', latest: c.output_lines });
    }
    result = combined;
  } else if (a.kind === 'approval' && b.kind === 'approval' && c.kind === 'approval') {
    result = {
      kind: 'approval',
      mode: merge('mode', a.mode, b.mode, c.mode),
      output_lines: merge('output_lines', a.output_lines, b.output_lines, c.output_lines),
    };
  }
  if (fields.length) return { kind: 'conflict', fields };
  return changed ? { kind: 'edit', config: { rule: result, limit } } : { kind: 'unchanged' };
}

export function sameGraphLink(first: GraphLink, latest: GraphLink): boolean {
  return first.id === latest.id && first.from === latest.from && first.to === latest.to &&
    first.paused === latest.paused && mergeGraphLink(first, latest, first).kind === 'unchanged';
}
