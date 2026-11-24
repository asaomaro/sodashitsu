import { describe, expect, it } from 'vitest';
import type { GraphArrangement, GraphPane, GraphPosition } from '../src/agent-graph';
import { captureMovement, sameMovementOrigin } from '../src/graph-placement';
import { frameAround, frameRectOf } from '../src/graph-viewport';
import { P, T, W } from './fixtures';

const secondary = '7a752047-1566-440c-815f-245169c25005';
const otherTab = 'fdad2a75-57a8-4d93-adef-34cfbb62a8a6';
const original = { pane_id: P, x: 40, y: 60 };
const desired = { pane_id: P, x: 240, y: 160 };

it('keeps the same margins when a worktree frame follows the displayed children', () => {
  const first = frameRectOf([{ x: 40, y: 60 }])!;
  const next = frameRectOf([{ x: 440, y: 360 }])!;
  expect(frameAround([first])).toEqual({ x: 0, y: -20, w: 360, h: 200 });
  expect(frameAround([first, next])).toEqual({ x: 0, y: -20, w: 760, h: 500 });
  expect(frameAround([])).toBeNull();
});

function node(pane_id: string): GraphPane {
  return { pane_id, label: null, kind: 'terminal', run_id: null, agent: null, subagents: null };
}
function placement(revision: number, tab = T, entries: readonly GraphPosition[] = [original]): GraphArrangement {
  return {
    revision,
    workspaces: [{
      workspace_id: W, label: '検証', group_id: null,
      tabs: [{ tab_id: tab, label: '端末', panes: entries.map(row => node(row.pane_id)) }],
    }],
    positions: new Map(entries.map(row => [row.pane_id, row])),
    frames: new Map([[W, { workspace_id: W, x: 20, y: 20, width: 320, height: 140 }]]),
    worktreeFrames: [],
    unplaced: new Set(),
  };
}

describe('graph placement intent', () => {
  it('checks captured coordinates and exact membership across revisions', () => {
    const intent = captureMovement(placement(1), [desired])!;
    expect(intent.base_revision).toBe(1);
    expect(sameMovementOrigin(intent, placement(2))).toBe(true);
    expect(sameMovementOrigin(intent, placement(2, otherTab))).toBe(false);
    expect(sameMovementOrigin(intent, placement(2, T, [{ ...original, x: 40.125 }]))).toBe(false);
    expect(sameMovementOrigin(intent, placement(2, T, []))).toBe(false);
  });

  it('checks every placed member of a moving frame without accepting duplicates', () => {
    const scope = { kind: 'workspace', id: W } as const;
    const frame = captureMovement(placement(1), [desired], scope)!;
    const withSecond = placement(2, T, [original, { pane_id: secondary, x: 280, y: 60 }]);
    expect(sameMovementOrigin(frame, placement(2))).toBe(true);
    expect(sameMovementOrigin(frame, withSecond)).toBe(false);
    expect(sameMovementOrigin(captureMovement(placement(1), [desired])!, withSecond)).toBe(true);
    expect(captureMovement(placement(1), [desired, desired], scope)).toBeUndefined();
  });

  it('requires a worktree group to match its entire current membership and its captured points', () => {
    const otherWorkspace = 'c24e4b98-b23e-4daf-b533-d6d709bb6c8f';
    const key = 'n'.repeat(43);
    const scope = { kind: 'worktree', key } as const;
    const second = { pane_id: secondary, x: 420.125, y: 240 };
    const moves = [desired, { ...second, x: second.x + 200, y: second.y + 100 }];
    const full = placement(1, T, [original, second]);
    const workspace = full.workspaces[0];
    const group = {
      ...full,
      workspaces: [
        { ...workspace, tabs: [{ ...workspace.tabs[0], panes: [node(P)] }] },
        { ...workspace, workspace_id: otherWorkspace, tabs: [{ tab_id: otherTab, label: '別', panes: [node(secondary)] }] },
      ],
      worktreeFrames: [{ key, workspace_ids: [W, otherWorkspace], x: 0, y: -20, width: 760, height: 500 }],
    };

    const complete = captureMovement(group, moves, scope)!;
    expect(complete.origins.map(origin => origin.location.pane_id)).toEqual([P, secondary]);
    expect(captureMovement(group, [desired], scope)).toBeUndefined();
    expect(sameMovementOrigin(complete, { ...group, revision: 2 })).toBe(true);
    expect(sameMovementOrigin(complete, { ...group, worktreeFrames: [] })).toBe(false);
    expect(sameMovementOrigin(complete, {
      ...group, positions: new Map([[P, original]]), unplaced: new Set([secondary]),
    })).toBe(false);
    expect(sameMovementOrigin(complete, {
      ...group, positions: new Map([[P, original], [secondary, { ...second, x: second.x + .25 }]]),
    })).toBe(false);
  });

  it('draws a preview frame from the same outer card geometry as the fixed graph layout', () => {
    expect(frameRectOf([])).toBeNull();
    expect(frameRectOf([original])).toEqual({ x: 20, y: 20, w: 320, h: 140 });
    expect(frameRectOf([original, { x: 280.125, y: 220.25 }]))
      .toEqual({ x: 20, y: 20, w: 480.125, h: 300.25 });
  });
});
