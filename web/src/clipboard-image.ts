import { object, parseJSON, ProtocolError, text, uuid, type InputModes } from './protocol';

const formats = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];
const pathBytes = 4096;
export const clipboardImageBytes = 16 * 1024 * 1024;
export const clipboardChunkBytes = 256 * 1024;
export const clipboardReplyBytes = 2 * pathBytes + 64;
export const nativeClipboardStart = 'soda-native-clipboard-start';
export const nativeClipboardResult = 'soda-native-clipboard-result';
const nativeTransfer = Symbol.for('soda-native-clipboard-transfer');
type ClipboardDocument = EventTarget & { [nativeTransfer]?: string };

export interface ClipboardImageInput {
  read: (signal: AbortSignal) => Promise<Blob | {kind:'text'; text:string} | null>;
  fallback?: string;
  /** Menu paste may wait for an explicit clipboard permission prompt. */
  waitForPermission?: true;
  onFallback?: () => void;
  onFinished?: () => void;
  scope?: AbortSignal;
  modes: () => InputModes | null;
}

interface ClipboardKeyPress {
  code: string;
  scope: AbortSignal;
  fallback: boolean;
  ordinaryRepeat: boolean;
  listening: AbortController;
  acceptsFallback: () => boolean;
  acceptsRelease: () => boolean;
}

const pressedKeys = new WeakMap<Document, ClipboardKeyPress>();
const releasedKeys = new WeakMap<KeyboardEvent, ClipboardKeyPress>();

export function beginClipboardKey(doc: Document, scope: AbortSignal, code = 'KeyV'): ClipboardKeyPress {
  pressedKeys.get(doc)?.listening.abort();
  const press: ClipboardKeyPress = {
    code, scope, fallback: false, ordinaryRepeat: false, listening: new AbortController(),
    acceptsFallback: () => press.fallback && !scope.aborted,
    acceptsRelease: () => (press.fallback || press.ordinaryRepeat) && !scope.aborted,
  };
  pressedKeys.set(doc, press);
  // Observe the physical release even if focus moved to a different terminal
  // or if the original terminal was unmounted while the key was held.
  doc.addEventListener('keyup', event => {
    if (event.code !== code) return;
    pressedKeys.delete(doc);
    releasedKeys.set(event, press);
    press.listening.abort();
  }, { capture: true, signal: press.listening.signal });
  doc.addEventListener('keydown', event => {
    if (event.code !== code || event.repeat) return;
    pressedKeys.delete(doc);
    press.listening.abort();
  }, { capture: true, signal: press.listening.signal });
  return press;
}

export function clipboardKeyPress(doc: Document, event: KeyboardEvent): ClipboardKeyPress | undefined {
  if (event.type === 'keyup') {const press=releasedKeys.get(event);return press?.code===event.code?press:undefined;}
  if (event.type === 'keydown' && event.repeat) {const press=pressedKeys.get(doc);return press?.code===event.code?press:undefined;}
}

export function imageFromPaste(data: DataTransfer): File | undefined {
  const files = Array.from(data.files);
  if (!files.length) {
    for (const item of data.items) {
      if (item.kind !== 'file') continue;
      const file = item.getAsFile();
      if (file) files.push(file);
    }
  }
  for (const format of formats) {
    const current = files.find(file => file.type === format);
    if (current) return current;
  }
}

export async function readClipboardImage(signal: AbortSignal): Promise<Blob | null> {
  const clipboard = navigator.clipboard;
  if (typeof clipboard?.read !== 'function' || typeof navigator.permissions?.query !== 'function') return null;
  // Clipboard-read is queried only for the key gesture. Browser paste events
  // already carry the image, including in browsers without this permission.
  const permission = await navigator.permissions.query({ name: 'clipboard-read' as PermissionName });
  if (signal.aborted || permission.state === 'denied') return null;
  const items = await clipboard.read();
  for (const format of formats) {
    if (signal.aborted) return null;
    const current = items.find(item => item.types.includes(format));
    if (current) {
      const blob = await current.getType(format);
      return blob.type === format ? blob : new Blob([blob], { type: format });
    }
  }
  return null;
}

export function nativeClipboardRequestId(value: unknown): string | null {
  try { return uuid(value); } catch { return null; }
}

export function readNativeClipboardImage(
  document: ClipboardDocument,
  requestId: string,
  signal: AbortSignal,
): Promise<Blob | null> {
  if (signal.aborted) return Promise.resolve(null);
  return new Promise(resolve => {
    const finish = (value: Blob | null) => {
      if (document[nativeTransfer] === requestId) delete document[nativeTransfer];
      document.removeEventListener(nativeClipboardResult, receive);
      signal.removeEventListener('abort', cancelled);
      resolve(value);
    };
    const cancelled = () => finish(null);
    const receive = (event: Event) => {
      if (!(event instanceof CustomEvent) || event.detail?.id !== requestId) return;
      const { mime, data } = event.detail;
      if (signal.aborted || !formats.includes(mime) || typeof data !== 'string'
          || !data.length || data.length > Math.ceil(clipboardImageBytes / 3) * 4) {
        finish(null);
        return;
      }
      let bytes: Uint8Array<ArrayBuffer>;
      try {
        const decoded = atob(data);
        if (!decoded.length || decoded.length > clipboardImageBytes) {
          finish(null);
          return;
        }
        bytes = new Uint8Array(decoded.length);
        for (let index = 0; index < decoded.length; index++) bytes[index] = decoded.charCodeAt(index);
      } catch {
        finish(null);
        return;
      }
      finish(new Blob([bytes], { type: mime }));
    };
    document[nativeTransfer] = requestId;
    document.addEventListener(nativeClipboardResult, receive);
    signal.addEventListener('abort', cancelled, { once: true });
  });
}

export function clipboardImagePath(raw: string, maximum: number): string {
  return clipboardPathReply(parseJSON(raw, maximum));
}

export function clipboardPathReply(result: unknown): string {
  const path = text(object(result, ['path']).path, pathBytes);
  const leaf = /\/clipboard-images\/soda-image-([\da-f-]+)\.(?:png|jpg|gif|webp)$/u.exec(path);
  if (!path.startsWith('/') || !leaf || /\p{Cc}/u.test(path)) throw new ProtocolError();
  uuid(leaf[1]);
  return path;
}

export function clipboardChunkData(bytes: Uint8Array): string {
  const blocks: string[] = [];
  for (let i = 0; i < bytes.length; i += 8192) {
    blocks.push(String.fromCharCode(...bytes.subarray(i, i + 8192)));
  }
  return btoa(blocks.join(''));
}
