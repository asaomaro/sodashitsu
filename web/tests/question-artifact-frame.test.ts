import { afterEach, expect, it, vi } from 'vitest';
import { QuestionArtifactFrame } from '../src/question-artifact-frame';

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

it('requires the opaque source and nonce, pauses readiness during a document proof, and retires on navigation', () => {
  vi.useFakeTimers();
  const listeners = new Map<string, (event: any) => void>(), frameListeners = new Map<string, () => void>();
  const owner = {}, frame = { contentWindow: owner, title: '', referrerPolicy: '', src: '',
    setAttribute: vi.fn(), addEventListener: (name: string, fn: () => void) => frameListeners.set(name, fn),
    removeEventListener: vi.fn(), remove: vi.fn() };
  const windowStub = { addEventListener: (name: string, fn: (e: any) => void) => listeners.set(name, fn),
    removeEventListener: vi.fn(), setTimeout, clearTimeout };
  vi.stubGlobal('window', windowStub);
  vi.stubGlobal('document', { createElement: () => frame, activeElement: null });
  vi.stubGlobal('crypto', { randomUUID: vi.fn().mockReturnValueOnce('11111111-1111-4111-8111-111111111111').mockReturnValue('22222222-2222-4222-8222-222222222222') });
  const post = vi.fn(), close = vi.fn(), port = { postMessage: post, close, onmessage: null as null | ((e: any) => void), onmessageerror: null };
  const rendered = vi.fn(), pending = vi.fn(), failure = vi.fn(), navigation = vi.fn(), action = vi.fn();
  const instance = new QuestionArtifactFrame({ append: vi.fn() } as unknown as HTMLElement, 'html', '<p>hello</p>',
    { rendered, pending, failure, navigation, action, dark: false });
  frameListeners.get('load')!();
  const hello = listeners.get('message')!;
  const data = { type: 'soda.question.viewer', mode: 'html', nonce: '11111111-1111-4111-8111-111111111111' };
  hello({ source: {}, origin: 'null', ports: [port], data });
  hello({ source: owner, origin: 'https://untrusted.invalid', ports: [port], data });
  expect(post).not.toHaveBeenCalled();
  hello({ source: owner, origin: 'null', ports: [port], data });
  expect(post).toHaveBeenCalledWith({ type: 'render', source: '<p>hello</p>', dark: false });
  port.onmessage!({ data: { type: 'rendered' } });
  expect(rendered).toHaveBeenCalledTimes(1);
  frameListeners.get('load')!();
  expect(pending).toHaveBeenCalledOnce();
  port.onmessage!({ data: { type: 'key', action: 'next' } });
  expect(navigation).not.toHaveBeenCalled();
  port.onmessage!({ data: { type: 'document-proof', probe: 'wrong' } });
  expect(rendered).toHaveBeenCalledTimes(1);
  port.onmessage!({ data: { type: 'document-proof', probe: '22222222-2222-4222-8222-222222222222' } });
  expect(rendered).toHaveBeenCalledTimes(2);
  port.onmessage!({ data: { type: 'key', action: 'next' } });
  expect(navigation).toHaveBeenCalledExactlyOnceWith('next');
  frameListeners.get('load')!();
  expect(failure).toHaveBeenCalledExactlyOnceWith('navigated', false);
  expect(close).toHaveBeenCalledOnce();
  instance.close();
});
