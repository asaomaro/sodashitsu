import { createPinia, setActivePinia } from 'pinia';
import { afterEach, expect, it, vi } from 'vitest';
import type { SummarySettings } from '@sodashitsu/protocol';
import { useSettingsStore } from '../adopted/packages/web/src/store/settings';

afterEach(() => vi.unstubAllGlobals());

it('shares automatic update through the summary writer and retires it on clear', () => {
  const storage = { getItem: vi.fn(() => 'true'), setItem: vi.fn(), removeItem: vi.fn() };
  vi.stubGlobal('localStorage', storage);
  vi.stubGlobal('window', { addEventListener: vi.fn() });
  setActivePinia(createPinia());
  const settings = useSettingsStore();
  const write = vi.fn((_value: SummarySettings | null) => {});
  settings.bindSummaryWriter(write);
  expect(settings.summarySettings.autoUpdate).toBe(false);
  const remote: SummarySettings = { kind: 'claude', model: '', effort: '', sessionId: '', notificationSummary: true, autoUpdate: true };
  settings.applySummarySettings(remote);
  expect(settings.summarySettings.autoUpdate).toBe(true);
  expect(write).not.toHaveBeenCalled();
  settings.setSummarySettings({ ...remote, autoUpdate: false });
  expect(write).toHaveBeenCalledOnce();
  expect(write.mock.calls[0]![0]?.autoUpdate).toBe(false);
  settings.applySummarySettings(remote);
  settings.clearSummarySettings();
  expect(settings.summaryConfigured).toBe(false);
  expect(settings.summarySettings.autoUpdate).toBe(false);
  expect(write).toHaveBeenLastCalledWith(null);
  expect(storage.getItem).not.toHaveBeenCalledWith('soda.summary.autoUpdate');
  expect(storage.setItem).not.toHaveBeenCalledWith('soda.summary.autoUpdate', expect.anything());
});
