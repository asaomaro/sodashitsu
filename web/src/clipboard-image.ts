import { object, parseJSON, ProtocolError, text, uuid, type InputModes } from './protocol';

const formats = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];
const pathBytes = 4096;
export const clipboardImageBytes = 16 * 1024 * 1024;
export const clipboardReplyBytes = 2 * pathBytes + 64;

export interface ClipboardImageInput {
  read: (signal: AbortSignal) => Promise<Blob | null>;
  fallback?: string;
  onFallback?: () => void;
  scope?: AbortSignal;
  modes: () => InputModes | null;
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

export function clipboardImagePath(raw: string, maximum: number): string {
  const path = text(object(parseJSON(raw, maximum), ['path']).path, pathBytes);
  const leaf = /\/clipboard-images\/soda-image-([\da-f-]+)\.(?:png|jpg|gif|webp)$/u.exec(path);
  if (!path.startsWith('/') || !leaf || /\p{Cc}/u.test(path)) throw new ProtocolError();
  uuid(leaf[1]);
  return path;
}
