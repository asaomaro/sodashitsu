import type { Snapshot } from '../src/protocol';

export interface MeasuredView { cols: number; rows: number; pixelWidth?: number; pixelHeight?: number }
/** Clamp a visible measured area to the real limits carried by its committed frame. */
export function resizeForFrame(size: MeasuredView, frame: Snapshot): [number, number, number, number] | null {
  const { cols, rows, pixelWidth, pixelHeight } = size, limits = frame.header.limits;
  if (!pixelWidth || !pixelHeight || cols < 1 || rows < 1) return null;
  const targetRows = Math.min(rows, limits.max_rows);
  const targetCols = Math.min(cols, limits.max_columns, Math.floor(limits.visible_cells / targetRows),
    Math.floor(limits.allocated_cells / (2 * targetRows + limits.scrollback)));
  if (targetCols < limits.min_columns || targetRows < 1) return null;
  return [targetCols, targetRows, Math.min(65535, Math.round(pixelWidth * targetCols / cols)),
    Math.min(65535, Math.round(pixelHeight * targetRows / rows))];
}
