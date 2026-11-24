import { describe, expect, it } from 'vitest';
import { fitGraphView, graphToScreen, screenToGraph, snapToGrid, zoomGraphAt } from '../src/graph-viewport';

describe('graph viewport', () => {
  it('keeps the pointer over the same world point while zooming', () => {
    const before = { zoom: 0.75, panX: -160.25, panY: 25.75 };
    const anchor = { x: 172, y: 94 };
    const world = screenToGraph(before, anchor);
    const after = zoomGraphAt(before, 4, anchor);
    expect(after.zoom).toBe(2);
    expect(graphToScreen(after, world).x).toBeCloseTo(anchor.x);
    expect(graphToScreen(after, world).y).toBeCloseTo(anchor.y);
  });

  it('fits the frames at no more than their original size and clamps extreme spans', () => {
    expect(fitGraphView([{ x: -100, y: 20, w: 200, h: 80 }], { w: 400, h: 300 }))
      .toEqual({ zoom: 1, panX: 200, panY: 90 });
    const extreme = fitGraphView([
      { x: -1_000_000, y: -1_000_000, w: 200, h: 80 },
      { x: 1_000_000, y: 1_000_000, w: 200, h: 80 },
    ], { w: 400, h: 300 });
    expect(extreme).toEqual({ zoom: 0.25, panX: 175, panY: 140 });
  });

  it('keeps the fixed reference grid including negative half steps', () => {
    expect(snapToGrid(-10)).toBe(0);
    expect(snapToGrid(-30)).toBe(-20);
    expect(snapToGrid(51)).toBe(60);
  });
});
