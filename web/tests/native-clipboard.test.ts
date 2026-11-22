import { describe, expect, test } from 'vitest';
import { nativeClipboardRequestId, nativeClipboardResult, readNativeClipboardImage } from '../src/clipboard-image';

const own = 'a1e5d320-abcd-4821-b0a4-7fc6edcafc01';
const other = 'a1e5d320-abcd-4821-b0a4-7fc6edcafc02';

function deliver(target: EventTarget, id: string, mime: string, data: string) {
  target.dispatchEvent(new CustomEvent(nativeClipboardResult, { detail: { id, mime, data } }));
}

describe('native clipboard result', () => {
  test('ignores another operation and returns the exact typed bytes once', async () => {
    const events = new EventTarget();
    const controller = new AbortController();
    expect(nativeClipboardRequestId(own)).toBe(own);
    expect(nativeClipboardRequestId(42)).toBeNull();
    const pending = readNativeClipboardImage(events, own, controller.signal);
    deliver(events, other, 'image/png', 'cG5n');
    deliver(events, own, 'image/jpeg', 'AAEC/w==');
    const image = await pending;
    expect(image?.type).toBe('image/jpeg');
    expect([...new Uint8Array(await image!.arrayBuffer())]).toEqual([0, 1, 2, 255]);
  });

  test('drops late results after cancellation and rejects invalid formats or data', async () => {
    const events = new EventTarget();
    const controller = new AbortController();
    const pending = readNativeClipboardImage(events, own, controller.signal);
    controller.abort();
    deliver(events, own, 'image/png', 'cG5n');
    expect(await pending).toBeNull();
    expect(await readNativeClipboardImage(events, own, controller.signal)).toBeNull();

    for (const [mime, data] of [['text/plain', 'cG5n'], ['image/png', 'not/base64?']]) {
      const rejected = readNativeClipboardImage(events, own, new AbortController().signal);
      deliver(events, own, mime!, data!);
      expect(await rejected).toBeNull();
    }
  });
});
