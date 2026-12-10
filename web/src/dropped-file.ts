import { appJSON } from './apps';
import type { Locality } from './terminal-file-api';
import { pasteInput } from './keyboard';
import { object, ProtocolError, text, uuid, type InputModes, type UUID } from './protocol';

export const droppedFileLimit = 256 * 1024 * 1024;
export const droppedFileHold = 20_000;
const pathBytes = 4096;
export const droppedFileReplyBytes = 2 * pathBytes + 64;
const encoder = new TextEncoder();

export interface DroppedFileInput {
  readonly files?: readonly File[];
  readonly fileUris?: readonly string[];
  readonly locality?: Locality;
  readonly cancel?: AbortSignal;
  readonly progress?: (state: string) => void;
  readonly onFinished?: () => void;
  readonly run: UUID;
  readonly beganAt: number;
  readonly scope: AbortSignal;
  readonly modes: () => InputModes | null;
  readonly selected?: Promise<boolean>;
}

/** A deferred UI result belongs only to its original operation and focus owner. */
export function fileFocusRestorable(operation: number, currentOperation: number, revision: number,
  currentRevision: number, owner: boolean, sameRun: boolean, focusStillOwned: boolean): boolean {
  return operation === currentOperation && revision === currentRevision && owner && sameRun && focusStillOwned;
}

export function fileDrag(transfer: DataTransfer | null): boolean {
  return transfer !== null && Array.from(transfer.types).includes('Files');
}

type DropResult = { files: File[] } | { code: 'dropped_file_multiple' | 'dropped_file_folder' |
  'dropped_file_invalid' | 'dropped_file_limit' };

export function validateDroppedFiles(files: File[]): DropResult {
  if (!files.length) return { code: 'dropped_file_invalid' };
  if (files.length > 8) return { code: 'dropped_file_multiple' };
  if (files.some(file => file.size > droppedFileLimit) || files.reduce((n, file) => n + file.size, 0) > droppedFileLimit)
    return { code: 'dropped_file_limit' };
  return { files };
}
export function readDroppedFile(transfer: DataTransfer, allowLarge = false): DropResult {
  const items = Array.from(transfer.items).filter(item => item.kind === 'file');
  const files: File[] = [];
  if (items.length) {
    if (items.length !== transfer.files.length) return { code: 'dropped_file_invalid' };
    for (const item of items) {
      let entry: FileSystemEntry | null | undefined;
      try { entry = item.webkitGetAsEntry?.(); } catch { /* unavailable */ }
      if (entry?.isDirectory) return { code: 'dropped_file_folder' };
      const file = item.getAsFile();
      if (!file) return { code: 'dropped_file_invalid' };
      if (!entry?.isFile && !file.size && !file.type) return { code: 'dropped_file_folder' };
      files.push(file);
    }
  } else {
    for (const file of Array.from(transfer.files)) {
      if (!file.size && !file.type) return { code: 'dropped_file_folder' };
      files.push(file);
    }
  }
  if (allowLarge) { if (!files.length) return { code: 'dropped_file_invalid' }; if (files.length > 8) return { code: 'dropped_file_multiple' }; return { files }; }
  return validateDroppedFiles(files);
}

export function terminalDrag(transfer: DataTransfer | null): boolean {
  return !!transfer && (fileDrag(transfer) || Array.from(transfer.types).includes('text/uri-list'));
}
export function hasFileUri(transfer: DataTransfer | null): boolean {
  if (!transfer) return false;
  try { return transfer.getData('text/uri-list').split(/\r\n|\n/u).some(line => /^file:/iu.test(line)); }
  catch { return false; }
}
export function fileUrisFromTransfer(transfer: DataTransfer | null): string[] {
  if (!transfer) return [];
  let value = ''; try { value = transfer.getData('text/uri-list'); } catch { return []; }
  const lines = value.split(/\r\n|\n/u).filter(line => line.length > 0 && !line.startsWith('#'));
  return lines.length && lines.every(line => /^file:/iu.test(line)) ? lines : [];
}
export type TerminalDropResult = { files?: File[]; fileUris?: string[] } | { code: 'dropped_file_multiple' | 'dropped_file_folder' | 'dropped_file_invalid' | 'dropped_file_limit' };
export function readTerminalDrop(transfer: DataTransfer): TerminalDropResult {
  const fileUris = fileUrisFromTransfer(transfer);
  if (fileUris.length > 8) return { code:'dropped_file_multiple' };
  if (!fileDrag(transfer)) return fileUris.length ? { fileUris } : { code:'dropped_file_invalid' };
  const result = readDroppedFile(transfer, fileUris.length > 0);
  return 'code' in result ? result : { files: result.files, ...(fileUris.length ? { fileUris } : {}) };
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

export function droppedFilePaste(paths: string | readonly string[], modes: InputModes): Uint8Array {
  const values = typeof paths === 'string' ? [paths] : paths;
  const quoted = values.map(path => "'" + path.replaceAll("'", "'\\''") + "'").join(' ') + ' ';
  const bytes = encoder.encode(pasteInput(quoted, modes));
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
    case 'dropped_file_multiple': return '一度に送れるファイルは8件までです。';
    case 'dropped_file_folder': return 'フォルダ、または通常ファイルと確認できない項目は送れません。';
    case 'dropped_file_invalid': return 'ファイルを受け付けられませんでした。';
    case 'dropped_file_limit': return '合計256 MiBまで送れます。';
    case 'dropped_file_busy': return '別のファイルを送信中です。';
    case 'dropped_file_timeout': return '待ち時間を超えたため貼り付けませんでした。保存済みのコピーが残る場合があります。';
    case 'dropped_file_cancelled': return '送信を取り消しました。保存済みのコピーが残る場合があります。';
    case 'outcome_unknown': return '保存結果を確認できません。自動再送はせず、コピーが残る場合があります。';
    case 'dropped_file_storage': return 'ファイルをサーバーへ保存できませんでした。';
    case 'dropped_file_path': return '保存先を確認できなかったため、端末に貼り付けられませんでした。';
  }
}
