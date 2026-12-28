import { clampTerminalSize } from "@sodashitsu/protocol";
import type { DirectTerminal as Terminal } from "../../../../../src/direct-terminal.js";

/** セル（1 文字分）の CSS 上の寸法。 */
export interface CellSize {
  width: number;
  height: number;
}

export interface Dimensions {
  cols: number;
  rows: number;
}

/**
 * 枠の大きさ（CSS px）とセルの寸法から cols/rows を求める純関数（architecture.md「term/measure」）。
 * xterm.js のセルの寸法の取得自体は呼び出し側（`term/ViewSync`）が行う（この部品は DOM も xterm.js も参照しない）。
 * 結果はサーバのスキーマの上限（1 辺 4096・面積 1,000,000 セル。`@sodashitsu/protocol` の `clampTerminalSize`）に丸める——上限の外の `client.view` は
 * 要求ごと断られ、表示も大きさも変わらなくなる（20260927-server-size-input-limits。異常に小さいセルの寸法・巨大な枠でも範囲の内の値を送る）。
 */
export function measure(containerWidth: number, containerHeight: number, cell: CellSize): Dimensions {
  return clampTerminalSize(containerWidth / cell.width, containerHeight / cell.height);
}

let lastMeasuredCellSize: CellSize | null = null;

/** 直近に実測できたセル寸法（未計測の新規ペインで仮 9×18 による一瞬の縮小を防ぐ）。 */
export function getLastMeasuredCellSize(): CellSize | null {
  return lastMeasuredCellSize;
}

/**
 * 実物のセルの寸法を xterm.js から読む（`term/ViewSync`・`mobile/TouchScroll` で共有。T2）。
 * xterm.js は公開 API でこれを出していないため、`@xterm/addon-fit` と同じ内部 API を読む
 * （happy-dom 等レイアウトの無い環境では 0 のままなので、既定値にフォールバックする）。
 */
export function getCellSize(term: Terminal): CellSize {
  const core = (term as unknown as { _core?: { _renderService?: { dimensions?: { css?: { cell?: CellSize } } } } })._core;
  const cell = core?._renderService?.dimensions?.css?.cell;
  if (cell && cell.width > 0 && cell.height > 0) {
    lastMeasuredCellSize = { width: cell.width, height: cell.height };
    return cell;
  }
  return lastMeasuredCellSize ?? { width: 9, height: 18 };
}
