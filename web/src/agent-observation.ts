/** Readonly current observation. Screen evidence is never an input or readiness grant. */
import {appJSON} from './apps';
import {integer, object, ProtocolError, text, uuid, type UUID} from './protocol';
export const AGENT_REQUEST_BYTES = 2048;
export const AGENT_REPLY_BYTES = 4096;
export const AGENT_ERROR_BYTES = 512;
export const AGENT_FRESH_MS = 5000;
export const agentKinds = ['pi', 'claude', 'codex', 'gemini', 'cursor', 'devin', 'agy', 'cline', 'opencode', 'copilot', 'kimi', 'kiro', 'droid', 'amp', 'grok', 'hermes', 'kilo', 'qodercli', 'qwen', 'letta', 'maki', 'muse', 'bob', 'omp', 'mastracode'] as const;
export type AgentKind = typeof agentKinds[number];
export type AgentState = 'idle' | 'working' | 'blocked' | 'unknown';
export type AgentEvidence = 'screen_idle' | 'screen_working' | 'screen_blocked' | 'none';
export type AgentStatus = 'observed' | 'unrecognized' | 'unknown' | 'not_running' | 'stale' | 'unsupported';
export interface AgentTarget {readonly workspace_id: UUID; readonly pane_id: UUID; readonly run_id: UUID}
export interface AgentSummary {readonly id: UUID; readonly kind: AgentKind; readonly state: AgentState; readonly evidence: AgentEvidence; readonly name?: string}
export interface AgentSnapshot extends AgentTarget {
  readonly version: 1; readonly observed_at: number; readonly expires_at: number;
  readonly status: AgentStatus; readonly agent: AgentSummary | null;
}
const fail = (): never => { throw new ProtocolError(); };
function choice<T extends string>(v: unknown, values: readonly T[]): T {
  return typeof v === 'string' && values.includes(v as T) ? v as T : fail();
}
export function agentName(value: unknown): string {
  const name = text(value, 32);
  return /^[a-z][a-z0-9_-]{0,31}$/.test(name) ? name : fail();
}
export function agentTarget(v: unknown): AgentTarget {
  const o = object(v, ['workspace_id','pane_id','run_id']);
  const target = {workspace_id: uuid(o.workspace_id), pane_id: uuid(o.pane_id), run_id: uuid(o.run_id)};
  if (new Set(Object.values(target)).size !== 3) fail();
  return Object.freeze(target);
}
export function agentJSON(raw: string, maximum = AGENT_REPLY_BYTES): unknown {
  return appJSON(raw, maximum, 4, 48);
}
export function agentBody(v: AgentTarget): string {
  const raw = JSON.stringify(agentTarget(v)); agentJSON(raw, AGENT_REQUEST_BYTES); return raw;
}
const states: Readonly<Record<AgentEvidence, AgentState>> = {
  screen_idle:'idle', screen_working:'working', screen_blocked:'blocked', none:'unknown',
};
export function agentSnapshot(v: unknown): AgentSnapshot {
  const o = object(v, ['version','workspace_id','pane_id','run_id','observed_at','expires_at','status','agent']);
  if (o.version !== 1) fail();
  const target = agentTarget({workspace_id:o.workspace_id,pane_id:o.pane_id,run_id:o.run_id});
  const observed_at = integer(o.observed_at, 1, Number.MAX_SAFE_INTEGER - AGENT_FRESH_MS);
  const expires_at = integer(o.expires_at, 1, Number.MAX_SAFE_INTEGER);
  if (expires_at !== observed_at + AGENT_FRESH_MS) fail();
  const status = choice(o.status, ['observed','unrecognized','unknown','not_running','stale','unsupported']);
  let agent: AgentSummary | null = null;
  if (o.agent !== null) {
    const hasName = !!o.agent && typeof o.agent === 'object' && Object.hasOwn(o.agent, 'name');
    const a = object(o.agent, hasName ? ['id','kind','state','evidence','name'] : ['id','kind','state','evidence']);
    const id = uuid(a.id), kind = choice(a.kind, agentKinds);
    const state = choice(a.state, ['idle','working','blocked','unknown']);
    const evidence = choice(a.evidence, ['screen_idle','screen_working','screen_blocked','none']);
    if (Object.values(target).includes(id) || states[evidence] !== state) fail();
    agent = Object.freeze({id,kind,state,evidence,...(hasName ? {name: agentName(a.name)} : {})});
  }
  if ((status === 'observed') !== (agent !== null)) fail();
  const result: AgentSnapshot = Object.freeze({version:1,...target,observed_at,expires_at,status,agent});
  agentJSON(JSON.stringify(result)); return result;
}
export function correlatedAgent(v: unknown, target: AgentTarget): AgentSnapshot {
  const expected = agentTarget(target), result = agentSnapshot(v);
  if (result.workspace_id !== expected.workspace_id || result.pane_id !== expected.pane_id || result.run_id !== expected.run_id) fail();
  return result;
}
export function agentErrorCode(status: number, raw: string): string {
  const envelope = object(agentJSON(raw, AGENT_ERROR_BYTES), ['error']);
  const code = text(object(envelope.error, ['code']).code, 64);
  const allowed: Record<number, readonly string[]> = {
    400:['agent_invalid'], 401:['authentication_required'], 403:['origin_or_host_rejected'], 404:['agent_not_found'],
    405:['method_not_allowed'], 409:['agent_changed'], 413:['input_limit'], 429:['agent_busy'],
    503:['agent_cancelled','agent_internal','unavailable'], 504:['deadline'],
  };
  if (!allowed[status]?.includes(code)) fail();
  return code === 'authentication_required' ? 'unauthorized' : code === 'origin_or_host_rejected' ? 'forbidden'
    : code === 'input_limit' ? 'observation_limit' : code;
}
