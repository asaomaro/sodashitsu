import { describe, expect, it } from 'vitest';
import type { Snapshot } from '../src/protocol';
import { resizeForFrame } from './native-resize';

const frame = { header: { limits: { min_columns: 2, max_columns: 120, max_rows: 60,
  visible_cells: 6000, allocated_cells: 800000, scrollback: 5000 } } } as Snapshot;

describe('native measured resize', () => {
  it('keeps valid measured size and scales pixels when native limits constrain it', () => {
    expect(resizeForFrame({ cols: 80, rows: 30, pixelWidth: 800, pixelHeight: 600 }, frame)).toEqual([80, 30, 800, 600]);
    expect(resizeForFrame({ cols: 160, rows: 50, pixelWidth: 1600, pixelHeight: 1000 }, frame)).toEqual([120, 50, 1200, 1000]);
  });
  it('does not resize an unmeasured or too-small terminal', () => {
    expect(resizeForFrame({ cols: 1, rows: 1, pixelWidth: 0, pixelHeight: 0 }, frame)).toBeNull();
    expect(resizeForFrame({ cols: 1, rows: 1, pixelWidth: 8, pixelHeight: 16 }, frame)).toBeNull();
  });
});
