import { DirectTerminal as Headless, type DirectTerminal as Terminal } from '../src/direct-terminal';
import { expect, it, vi } from 'vitest';
import { NativeDisplay } from '../src/terminal';
import type { HostPalette, Snapshot } from '../src/protocol';
import { header, nativeRow } from '../tests/fixtures';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { NativeComposition } from './native-composition';
import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import { TERMINAL_PALETTES } from '@sodashitsu/protocol';

it('repaints native cells with the chosen palette while preserving OSC colors and focus reporting', async () => {
  const term = new Headless({ cols: 2, rows: 1, allowProposedApi: true });
  try {
    const widget = term as unknown as Terminal;
    const display = new NativeDisplay(widget);
    const h = header(); h.input.focus_reporting = true;
    h.palette = [['foreground', [4, 5, 6]]];
    const snapshot: Snapshot = { header: h, rows: new Map([['normal', nativeRow('normal', 'ab')], ['alternate', nativeRow('alternate', '  ')]]), exit: null, error: null, reset: true };
    widget.options.theme = { cursorAccent: '#010203', selectionBackground: '#aabbcc', selectionForeground: '#112233' };
    await display.apply(snapshot);
    const palette: HostPalette = { foreground: [10, 20, 30], background: [40, 50, 60], cursor: [70, 80, 90], ansi: Array.from({ length: 16 }, () => [1, 2, 3] as const) };
    await display.setPalette(palette, snapshot);
    const cell0 = term.buffer.active.getLine(0)?.getCell(0);
    expect(cell0?.getFgColor()).toBe((4 << 16) | (5 << 8) | 6);
    expect(cell0?.getBgColor()).toBe((40 << 16) | (50 << 8) | 60);
    expect(term.modes.sendFocusMode).toBe(true);
    expect(term.buffer.active.getLine(0)?.translateToString(false)).toBe('ab');
    expect(widget.options.theme).toMatchObject({ cursorAccent: '#010203', selectionBackground: '#aabbcc', selectionForeground: '#112233' });
    widget.options.theme = { cursorAccent: '#445566' };
    await display.apply(snapshot);
    expect(widget.options.theme).toMatchObject({ cursorAccent: '#445566' });
    expect(widget.options.theme?.selectionBackground).toBeUndefined();
  } finally { term.dispose(); }
});

it('sends the named fixed palette on theme and fit changes, including after reconnect', async () => {
  const composition = new NativeComposition({} as StoreAdapter, () => null);
  const client = composition.client;
  let connection: string | null = null;
  vi.spyOn(client, 'connectionId', 'get').mockImplementation(() => connection);
  const send = vi.spyOn(client, 'terminalTheme').mockResolvedValue();
  composition.sendTheme('solarized-light');
  expect(send).not.toHaveBeenCalled();
  connection = 'first'; client.phase = 'ready';
  composition.sendTheme('solarized-light');
  expect(send).toHaveBeenCalledTimes(1);
  expect(send.mock.calls[0]?.[0]).toMatchObject({ appearance: 'light', fit_suppressed: false,
    background: [253, 246, 227] });
  expect(send.mock.calls[0]?.[0].ansi).toHaveLength(TERMINAL_PALETTES['solarized-light'].ansi.length);
  await composition.port.request('client.fit', { enabled: false });
  expect(send.mock.calls.at(-1)?.[0].fit_suppressed).toBe(true);
  connection = 'second';
  composition.sendTheme('solarized-light'); // ThemeController.resend on opened
  expect(send.mock.calls.at(-1)?.[0]).toMatchObject({ appearance: 'light', fit_suppressed: true });
  await composition.port.request('client.fit', { enabled: true });
  expect(send.mock.calls.at(-1)?.[0].fit_suppressed).toBe(false);
});

it('keeps resize fenced until the current connection has accepted its theme', async () => {
  const composition = new NativeComposition({} as StoreAdapter, () => 'a');
  const client = composition.client;
  let connection = 'first';
  vi.spyOn(client, 'connectionId', 'get').mockImplementation(() => connection);
  client.phase = 'ready';
  const pending: { resolve: () => void; reject: (reason: Error) => void }[] = [];
  vi.spyOn(client, 'terminalTheme').mockImplementation(() => new Promise<void>((resolve, reject) => pending.push({ resolve, reject })));
  vi.spyOn(client, 'report').mockImplementation(() => {});
  vi.spyOn(client, 'view').mockResolvedValue();
  vi.spyOn(client, 'canResize').mockReturnValue(true);
  const resize = vi.spyOn(client, 'resize').mockResolvedValue('resized');
  const frame = header();
  frame.pane_id = 'a'; frame.run_id = 'run-a'; frame.cols = 80; frame.rows = 24;
  client.statuses.set('a', { status: 'running', run_id: 'run-a' } as never);
  const frames = (composition as unknown as { frames: Map<string, Snapshot> }).frames;
  frames.set('a', { header: frame, rows: new Map(), exit: null, error: null, reset: true });
  const payload = { workspaceId: 'workspace', tabId: 'tab', visible: [{ paneId: 'a', cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 }] };
  composition.sendTheme('dracula');
  const failed = composition.port.request('client.view', payload);
  pending[0]!.reject(new Error('failed'));
  await expect(failed).rejects.toThrow();
  expect(resize).not.toHaveBeenCalled();
  // A late success from another old-connection send cannot open the new fence.
  composition.sendTheme('dracula');
  connection = 'second';
  composition.sendTheme('solarized-light');
  const current = composition.port.request('client.view', payload);
  pending[1]!.resolve();
  await Promise.resolve(); await Promise.resolve();
  expect(resize).not.toHaveBeenCalled();
  pending[2]!.resolve();
  await current;
  expect(resize).toHaveBeenCalledOnce();
});

it('boots only the native cached theme before the module', () => {
  const boot = readFileSync(new URL('../public/theme-boot.js', import.meta.url), 'utf8');
  const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  expect(html.indexOf('src="/theme-boot.js"')).toBeLessThan(html.indexOf('type="module"'));
  const run = (auto: boolean, dark: boolean) => {
    const values: Record<string, string> = {}, attrs: Record<string, string> = {}, keys: string[] = [];
    const root = { setAttribute: (key: string, value: string) => { attrs[key] = value; },
      style: { setProperty: (key: string, value: string) => { values[key] = value; }, colorScheme: '' } };
    const cache = { auto, uiStyle: 'modern', buttonTheme: 'actions',
      fixed: { vars: { '--soda-bg': '#111111' }, colorScheme: 'dark' },
      light: { vars: { '--soda-bg': '#eeeeee' }, colorScheme: 'light' },
      dark: { vars: { '--soda-bg': '#222222' }, colorScheme: 'dark' } };
    runInNewContext(boot, { localStorage: { getItem: (key: string) => { keys.push(key); return JSON.stringify(cache); } },
      document: { documentElement: root }, matchMedia: () => ({ matches: dark }) });
    expect(keys).toEqual(['soda.native.themeBoot.v1']);
    expect(attrs).toEqual({ 'data-ui-style': 'modern', 'data-button-theme': 'actions' });
    return { values, root };
  };
  expect(run(false, false).values['--soda-bg']).toBe('#111111');
  expect(run(true, false).root.style.colorScheme).toBe('light');
  expect(run(true, true).values['--soda-bg']).toBe('#222222');
});
