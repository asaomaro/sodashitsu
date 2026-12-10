import { object, ProtocolError, text, uuid, type Document, type UUID } from './protocol';
import { parseItem, type OrganizationItem } from './workspace-organization';

export interface OrganizationItems {
  expected_projection: string;
  items: { workspace_id: UUID; member_ids: UUID[] }[];
  workspaces: { workspace_id: UUID; repo_key: string | null; worktree_key: string | null; is_main: boolean | null; representative: boolean; branch: string | null }[];
  order: OrganizationItem[];
  containers: { group_id: UUID | null; items: UUID[] }[];
}
const array = (v: unknown): unknown[] => { if (!Array.isArray(v) || v.length > 8192) throw new ProtocolError(); return v; };
const nullableText = (v: unknown): string | null => v === null ? null : text(v, 16384);
const nullableId = (v: unknown): UUID | null => v === null ? null : uuid(v);
const ids = (v: unknown): UUID[] => { const result = array(v).map(uuid); if (new Set(result).size !== result.length) throw new ProtocolError(); return result; };
export function organizationItems(value: unknown, document: Document): OrganizationItems {
  const root = object(value, ['expected_projection','items','workspaces','order','containers']);
  if (typeof root.expected_projection !== 'string' || !/^[0-9a-f]{64}$/.test(root.expected_projection)) throw new ProtocolError();
  const items = array(root.items).map(value => { const r = object(value, ['workspace_id','member_ids']); return { workspace_id: uuid(r.workspace_id), member_ids: ids(r.member_ids) }; });
  const workspaces = array(root.workspaces).map(value => {
    const r = object(value, ['workspace_id','repo_key','worktree_key','is_main','representative','branch']);
    if (r.is_main !== null && typeof r.is_main !== 'boolean' || typeof r.representative !== 'boolean') throw new ProtocolError();
    return { workspace_id: uuid(r.workspace_id), repo_key: nullableText(r.repo_key), worktree_key: nullableText(r.worktree_key), is_main: r.is_main as boolean|null, representative: r.representative, branch: nullableText(r.branch) };
  });
  const order = array(root.order).map(parseItem);
  const containers = array(root.containers).map(value => { const r=object(value,['group_id','items']); return { group_id: nullableId(r.group_id), items: ids(r.items) }; });
  const domain = new Map(document.snapshot.workspaces.map(w => [w.id,w]));
  const facts = new Map(workspaces.map(w => [w.workspace_id,w]));
  const groups = new Set(document.snapshot.groups.map(g => g.id));
  if (facts.size !== workspaces.length || facts.size !== domain.size || [...domain.keys()].some(id => !facts.has(id))) throw new ProtocolError();
  const projected = new Map(items.map(item => [item.workspace_id,item]));
  if (projected.size !== items.length) throw new ProtocolError();
  const members = new Set<string>();
  for (const item of items) {
    if (!domain.has(item.workspace_id) || !item.member_ids.includes(item.workspace_id)) throw new ProtocolError();
    for (const id of item.member_ids) { if (members.has(id) || !domain.has(id)) throw new ProtocolError(); members.add(id); }
  }
  if (members.size !== domain.size) throw new ProtocolError();
  const containerGroups = new Set<string|null>(), placed = new Set<string>();
  for (const container of containers) {
    if (containerGroups.has(container.group_id) || container.group_id !== null && !groups.has(container.group_id)) throw new ProtocolError();
    containerGroups.add(container.group_id);
    for (const id of container.items) { if (placed.has(id) || !projected.has(id)) throw new ProtocolError(); placed.add(id); }
  }
  if (containerGroups.size !== groups.size+1 || !containerGroups.has(null) || placed.size !== projected.size) throw new ProtocolError();
  const orderGroups = new Set<string>(); let ungrouped = 0;
  for (const item of order) {
    if (item.kind === 'group') { if (!groups.has(item.group_id) || orderGroups.has(item.group_id)) throw new ProtocolError(); orderGroups.add(item.group_id); }
    else if (item.kind === 'ungrouped') ungrouped++;
    else throw new ProtocolError();
  }
  if (orderGroups.size !== groups.size || ungrouped !== 1) throw new ProtocolError();
  const expectedOrder: OrganizationItem[] = document.snapshot.groups.map(group => ({ kind: 'group', group_id: group.id }));
  const before = document.ungrouped_before_group_id ? expectedOrder.findIndex(item => item.kind === 'group' && item.group_id === document.ungrouped_before_group_id) : -1;
  expectedOrder.splice(before < 0 ? expectedOrder.length : before, 0, { kind: 'ungrouped' });
  if (JSON.stringify(order) !== JSON.stringify(expectedOrder)) throw new ProtocolError();
  if (JSON.stringify(containers.map(c => c.group_id)) !== JSON.stringify(order.map(item => item.kind === 'group' ? item.group_id : null))) throw new ProtocolError();
  const placedExpected = new Set<string>();
  for (const container of containers) {
    const expected: string[] = [];
    for (const workspace of document.snapshot.workspaces) {
      if (workspace.group_id !== container.group_id) continue;
      const item = items.find(value => value.member_ids.includes(workspace.id));
      if (!item) throw new ProtocolError();
      if (!placedExpected.has(item.workspace_id)) { placedExpected.add(item.workspace_id); expected.push(item.workspace_id); }
    }
    if (JSON.stringify(container.items) !== JSON.stringify(expected)) throw new ProtocolError();
  }
  return { expected_projection: root.expected_projection, items, workspaces, order, containers };
}
