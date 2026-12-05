import { Terminal as Headless } from '@xterm/headless';
import type { Terminal } from '@xterm/xterm';
import { expect, it, vi } from 'vitest';
import { NativeDisplay } from '../src/terminal';
import type { HostPalette, Snapshot } from '../src/protocol';
import { header, nativeRow } from '../tests/fixtures';

it('repaints native cells with the chosen palette while preserving OSC colors and focus reporting', async () => {
  const term = new Headless({ cols: 2, rows: 1, allowProposedApi: true });
  try {
    const display = new NativeDisplay(term as unknown as Terminal), write = vi.spyOn(term, 'write');
    const h = header(); h.input.focus_reporting = true;
    h.palette = [['foreground', [4, 5, 6]]];
    const snapshot: Snapshot = { header: h, rows: new Map([['normal', nativeRow('normal', 'ab')], ['alternate', nativeRow('alternate', '  ')]]), exit: null, error: null, reset: true };
    await display.apply(snapshot);
    const palette: HostPalette = { foreground: [10, 20, 30], background: [40, 50, 60], cursor: [70, 80, 90], ansi: Array.from({ length: 16 }, () => [1, 2, 3] as const) };
    await display.setPalette(palette, snapshot);
    const repaint = String(write.mock.lastCall?.[0]);
    expect(repaint).toContain('38;2;4;5;6');
    expect(repaint).toContain('48;2;40;50;60');
    expect(repaint).not.toMatch(/\x1b\[\?1004[hl]/);
    expect(term.buffer.active.getLine(0)?.translateToString(false)).toBe('ab');
  } finally { term.dispose(); }
});
