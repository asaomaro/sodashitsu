import { describe, expect, it, vi } from 'vitest';
import type { Client } from '../src/client';
import { WebPreferencesController } from './web-preferences';
import { webPreferences } from '../src/web-preferences';

const tick = async () => { await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); };
describe('shared web preferences', () => {
  it('rejects unknown fields and malformed typed snapshot values', () => {
    expect(() => webPreferences({ revision: null, values: { unknown: true } })).toThrow();
    expect(() => webPreferences({ revision: null, values: { themeAuto: 'yes' } })).toThrow();
    expect(webPreferences({ revision: null, values: { themeAuto: false } }).values).toEqual({ themeAuto: false });
  });
  it('reads empty state without seeding, sends only explicit shared values, and resets explicitly', async () => {
    const client = { phase: 'ready', connectionId: 'c', getWebPreferences: vi.fn(async () => ({ revision: null, values: {} })),
      patchWebPreferences: vi.fn(async () => ({ revision: 'r', values: { theme: 'nord' } })) } as unknown as Client;
    const apply = vi.fn(), notice = vi.fn(), controller = new WebPreferencesController(client, apply, notice);
    controller.open(); await tick();
    expect(client.patchWebPreferences).not.toHaveBeenCalled();
    controller.write({ theme: 'nord', sidebarWidth: 300, tabBarAlways: undefined }); await tick();
    expect(client.patchWebPreferences).toHaveBeenCalledWith({ expected_revision: null, set: { theme: 'nord' }, reset: ['tabBarAlways'] });
    expect(apply).toHaveBeenLastCalledWith({ theme: 'nord' }, false);
  });

  it('does not replay a rejected save and discards the old connection result', async () => {
    let reject!: (reason: unknown) => void;
    const pending = new Promise<never>((_, fail) => { reject = fail; });
    const client = { phase: 'ready', connectionId: 'old', getWebPreferences: vi.fn(async () => ({ revision: null, values: {} })),
      patchWebPreferences: vi.fn(() => pending) } as unknown as Client;
    const apply = vi.fn(), notice = vi.fn(), controller = new WebPreferencesController(client, apply, notice);
    controller.open(); await tick(); controller.write({ theme: 'nord' });
    controller.close(); (client as unknown as { connectionId: string }).connectionId = 'new';
    reject(new Error('lost')); await tick();
    expect(client.patchWebPreferences).toHaveBeenCalledTimes(1);
    expect(apply).toHaveBeenCalledTimes(1);
    expect(notice).toHaveBeenCalled();
  });
});
