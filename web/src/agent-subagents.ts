import { integer, object, ProtocolError, text, uuid } from './protocol';
import { displayTarget, type DisplayTarget } from './agent-display';

export interface SubagentSnapshot { report_revision: string | null; count: number | null; agents: { agent_id: string; agent_type: string; started_at_ms: number | null }[]; list_truncated: boolean; count_incomplete: boolean }
export function agentSubagents(value: unknown, target: DisplayTarget): SubagentSnapshot {
  const row = object(value, ['version','workspace_id','pane_id','run_id','status','count','agents','list_truncated','count_incomplete','report_revision']);
  if (row.version !== 1 || row.workspace_id !== target.workspace_id || row.pane_id !== target.pane_id || row.run_id !== target.run_id ||
      typeof row.list_truncated !== 'boolean' || typeof row.count_incomplete !== 'boolean' || !Array.isArray(row.agents) || row.agents.length > 64) throw new ProtocolError();
  const report_revision = row.report_revision === null ? null : uuid(row.report_revision);
  const count = row.count === null ? null : integer(row.count, 0, 256);
  if ((count !== null && report_revision === null) || row.status !== (count === null ? 'unreported' : 'reported') ||
      (count === null ? row.agents.length !== 0 || row.list_truncated || row.count_incomplete :
        row.agents.length !== Math.min(count, 64) || row.list_truncated !== (count > 64))) throw new ProtocolError();
  const seen = new Set<string>();
  const agents = row.agents.map(input => {
    const item = object(input, ['agent_id','agent_type','started_at_ms']);
    // text enforces both valid Unicode and the UTF-8 byte limit used by Kind::parse.
    const id = text(item.agent_id, 128), kind = text(item.agent_type, 64);
    if (!/^[A-Za-z0-9_-]{1,128}$/.test(id) || seen.has(id) || !kind || /[\u0000-\u001f\u007f-\u009f]/u.test(kind)) throw new ProtocolError();
    seen.add(id);
    return { agent_id: id, agent_type: kind, started_at_ms: item.started_at_ms === null ? null : integer(item.started_at_ms, 0, Number.MAX_SAFE_INTEGER) };
  });
  return { report_revision, count, agents, list_truncated: row.list_truncated, count_incomplete: row.count_incomplete };
}
export const subagentTarget = displayTarget;
