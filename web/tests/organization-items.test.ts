import { describe, expect, it } from 'vitest';
import { organizationItems } from '../src/organization-items';
import { organizationBody, organizationSuccess } from '../src/workspace-organization';
import { document as decodeDocument } from '../src/protocol';
import { domain, W, C } from './fixtures';

const group = '66666666-6666-4666-8666-666666666666';
const tab = '77777777-7777-4777-8777-777777777777';
const pane = '88888888-8888-4888-8888-888888888888';

describe('workspace organization observations', () => {
  it('keeps a repository item together when its raw members have different groups', () => {
    const document = domain(), first = document.snapshot.workspaces[0]!;
    document.snapshot.groups.push({ id: group, label: 'group', collapsed: false });
    const secondTab = structuredClone(first.tabs[0]!);
    secondTab.id = tab; secondTab.focused_pane_id = pane;
    secondTab.layout = { kind: 'pane', pane_id: pane };
    secondTab.panes[0]!.id = pane;
    document.snapshot.workspaces.push({ ...first, id: C, group_id: group, active_tab_id: tab, tabs: [secondTab] });
    decodeDocument(document);
    const data = { expected_projection: 'a'.repeat(64), items: [{ workspace_id: W, member_ids: [W,C] }],
      workspaces: [
        { workspace_id: W, repo_key: '/repo/.git', worktree_key: '/repo/.git', is_main: true, representative: true, branch: null },
        { workspace_id: C, repo_key: '/repo/.git', worktree_key: '/repo/.git/worktrees/linked', is_main: false, representative: true, branch: null },
      ],
      order: [{ kind: 'group', group_id: group }, { kind: 'ungrouped' }],
      containers: [{ group_id: group, items: [W] }, { group_id: null, items: [] }] };
    expect(organizationItems(data, document).items[0]?.member_ids).toEqual([W,C]);
    expect(() => organizationItems({ ...data, containers: [{ group_id: group, items: [] }, { group_id: null, items: [W] }] }, document)).toThrow();
    expect(() => organizationItems({ ...data, order: [{ kind: 'workspace', workspace_id: W }, ...data.order] }, document)).toThrow();
  });
  it('accepts a null reply target only for the ungrouped move', () => {
    const request = { op: 'move_item_before', item: { kind: 'ungrouped' }, before: null, expected_projection: 'b'.repeat(64) } as const;
    expect(organizationBody(request)).toContain('move_item_before');
    expect(organizationSuccess({ status:'ok', op:'move_item_before', result:'changed', target_id:null }, request)).toBe('changed');
    expect(() => organizationSuccess({ status:'ok', op:'move_item_before', result:'changed', target_id:null },
      { ...request, item: { kind:'workspace', workspace_id:W } })).toThrow();
  });
});
