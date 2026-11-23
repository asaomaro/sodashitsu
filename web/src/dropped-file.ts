import { appJSON } from './apps';
import { pasteInput } from './keyboard';
import { object, ProtocolError, text, uuid, type InputModes, type UUID } from './protocol';

export const droppedFileLimit = 256 * 1024 * 1024;
export const droppedFileHold = 20_000;
const pathBytes = 4096;
export const droppedFileReplyBytes = 2 * pathBytes + 64;
const encoder = new TextEncoder();

export interface DroppedFileInput {
  readonly file: File;
  readonly run: UUID;
  readonly beganAt: number;
  readonly scope: AbortSignal;
  readonly modes: () => InputModes | null;
  readonly selected?: Promise<boolean>;
}

export function fileDrag(transfer: DataTransfer | null): boolean {
  return transfer !== null && Array.from(transfer.types).includes('Files');
}

type DropResult = { file: File } | { code: 'dropped_file_multiple' | 'dropped_file_folder' |
  'dropped_file_invalid' | 'dropped_file_limit' };

export function readDroppedFile(transfer: DataTransfer): DropResult {
  const items = Array.from(transfer.items).filter(item => item.kind === 'file');
  if (items.length > 1 || transfer.files.length > 1) return { code: 'dropped_file_multiple' };
  const item = items[0];
  let entry: FileSystemEntry | null | undefined;
  try { entry = item?.webkitGetAsEntry?.(); }
  catch { /* Some browsers expose the file without its filesystem entry. */ }
  if (entry?.isDirectory) return { code: 'dropped_file_folder' };
  const file = item?.getAsFile() ?? transfer.files[0];
  if (!file) return { code: 'dropped_file_invalid' };
  if (!entry?.isFile && !file.size && !file.type) return { code: 'dropped_file_folder' };
  if (file.size > droppedFileLimit) return { code: 'dropped_file_limit' };
  return { file };
}

export function droppedFileName(name: string): string {
  const bytes: number[] = [];
  for (const character of name) {
    const part = encoder.encode(character);
    if (bytes.length + part.length > 512) break;
    bytes.push(...part);
  }
  return btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}

export function droppedFilePath(raw: string, maximum: number): string {
  const path = text(object(appJSON(raw, maximum, 2, 2), ['path']).path, pathBytes);
  const parts = path.split('/');
  const name = parts.at(-1);
  const directory = parts.at(-2);
  if (!path.startsWith('/') || parts.length < 4 || parts.slice(1).some(part => !part || part === '.' || part === '..') ||
      parts.at(-3) !== 'dropped-files' || !directory?.startsWith('soda-drop-') || !name ||
      name === '.soda-drop' || /^\.+$|[\\:<>"|?*]/u.test(name) || encoder.encode(name).length > 200 ||
      /[\p{Cc}\u200e\u200f\u2028-\u202e\u2066-\u2069]/u.test(path)) throw new ProtocolError();
  uuid(directory.slice('soda-drop-'.length));
  return path;
}

export function droppedFilePaste(path: string, modes: InputModes): Uint8Array {
  const quoted = /^[A-Za-z0-9_\-.,/:@%+=\u0080-\uffff]+$/.test(path)
    ? path : "'" + path.replaceAll("'", "'\\''") + "'";
  const bytes = encoder.encode(pasteInput(quoted + ' ', modes));
  if (bytes.length > 8192) throw new ProtocolError();
  return bytes;
}

export function droppedFileError(status: number, raw: string): string {
  const codes: Record<number, readonly string[]> = {
    400: ['dropped_file_invalid'], 401: ['authentication_required'], 409: ['run_changed'],
    408: ['dropped_file_timeout'], 413: ['dropped_file_limit'], 429: ['dropped_file_busy'],
    503: ['dropped_file_storage', 'outcome_unknown'],
  };
  try {
    const outer = object(appJSON(raw, 1024, 3, 3), ['error']);
    const code = text(object(outer.error, ['code']).code, 48);
    if (codes[status]?.includes(code)) {
      return code === 'authentication_required' || code === 'run_changed' ? 'input_discarded' : code;
    }
  } catch { /* The outcome could not be confirmed from the response. */ }
  return 'outcome_unknown';
}

export function droppedFileMessage(code: string): string | undefined {
  switch (code) {
    case 'dropped_file_multiple': return '端末へはファイルを1件ずつドロップしてください。';
    case 'dropped_file_folder': return 'フォルダ、または通常ファイルと確認できない項目は送れません。';
    case 'dropped_file_invalid': return 'ファイルを受け付けられませんでした。';
    case 'dropped_file_limit': return '送れるファイルは256 MiBまでです。';
    case 'dropped_file_busy': return '別のファイルを送信中です。';
    case 'dropped_file_timeout': return 'ファイル送信の待ち時間を超えました。';
    case 'dropped_file_storage': return 'ファイルをサーバーへ保存できませんでした。';
    case 'dropped_file_path': return '保存先を確認できなかったため、端末に貼り付けられませんでした。';
  }
}
