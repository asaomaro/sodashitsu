import { describe, expect, it } from 'vitest';
import {
  droppedFileError, droppedFileLimit, droppedFileName, droppedFilePaste,
  droppedFilePath, droppedFileReplyBytes, fileDrag, fileFocusRestorable, readDroppedFile, readTerminalDrop, fileUrisFromTransfer, hasFileUri, validateDroppedFiles,
} from '../src/dropped-file';
import { ProtocolError, type InputModes } from '../src/protocol';

const id = 'bdfa45e1-78f2-462a-8181-aefa6178f4e1';
const base = '/tmp/state/dropped-files/soda-drop-' + id + '/';
const decoder = new TextDecoder();
const input = (bracketed_paste: boolean) => ({ bracketed_paste } as InputModes);
const encoded = (path: string) => JSON.stringify({ path });

function transfer(files: File[], entries: Array<'file' | 'directory' | null> = []) {
  return {
    types: ['Files'], files,
    items: entries.map((entry, index) => ({
      kind: 'file', getAsFile: () => files[index] ?? null,
      webkitGetAsEntry: () => entry ? { isFile: entry === 'file', isDirectory: entry === 'directory' } : null,
    })),
  } as unknown as DataTransfer;
}

describe('native dropped file envelopes', () => {
  it('captures exactly one File and distinguishes empty files from folders and ambiguous entries', () => {
    const empty = new File([], 'empty');
    const typedEmpty = new File([], 'empty.txt', { type: 'text/plain' });
    const ordinary = new File(['x'], 'plain');
    expect(fileDrag(null)).toBe(false);
    expect(fileDrag(transfer([ordinary]))).toBe(true);
    expect(readDroppedFile(transfer([empty], ['file']))).toEqual({ files: [empty] });
    expect(readDroppedFile(transfer([typedEmpty]))).toEqual({ files: [typedEmpty] });
    expect(readDroppedFile(transfer([ordinary]))).toEqual({ files: [ordinary] });
    expect(readDroppedFile(transfer([ordinary], ['directory']))).toEqual({ code: 'dropped_file_folder' });
    expect(readDroppedFile(transfer([empty]))).toEqual({ code: 'dropped_file_folder' });
    expect(readDroppedFile(transfer([]))).toEqual({ code: 'dropped_file_invalid' });
    expect(readDroppedFile(transfer([typedEmpty, ordinary]))).toEqual({ files: [typedEmpty, ordinary] });
    expect(readDroppedFile(transfer([ordinary], ['file', 'directory']))).toEqual({ code: 'dropped_file_invalid' });
  });

  it('keeps URI bytes intact and defers the copy limit until after original-path matching', () => {
    const big = new File(['x'], 'large'); Object.defineProperty(big,'size',{value:droppedFileLimit + 1});
    const input = { ...transfer([big]), getData: () => '# comment\r\nfile:///tmp/large\t\r\n', types:['Files','text/uri-list'] } as unknown as DataTransfer;
    expect(fileUrisFromTransfer(input)).toEqual(['file:///tmp/large\t']);
    expect(readTerminalDrop(input)).toEqual({files:[big],fileUris:['file:///tmp/large\t']});
    const mixed = { ...input, getData: () => 'file:///tmp/a\nhttps://example.test/x\n' } as unknown as DataTransfer;
    expect(fileUrisFromTransfer(mixed)).toEqual([]);
    expect(hasFileUri(mixed)).toBe(true);
    expect(readTerminalDrop(mixed)).toEqual({code:'dropped_file_limit'});
    const only = { types:['text/uri-list'], files:[], items:[], getData: () => 'file:///tmp/dir\n' } as unknown as DataTransfer;
    expect(readTerminalDrop(only)).toEqual({fileUris:['file:///tmp/dir']});
  });

  it('bounds declared browser file size without reading the file and encodes at most 512 name bytes', () => {
    const boundary = new File(['x'], 'boundary');
    Object.defineProperty(boundary, 'size', { value: droppedFileLimit });
    expect(readDroppedFile(transfer([boundary]))).toEqual({ files: [boundary] });
    const oversized = new File(['x'], 'oversized');
    Object.defineProperty(oversized, 'size', { value: droppedFileLimit + 1 });
    expect(readDroppedFile(transfer([oversized]))).toEqual({ code: 'dropped_file_limit' });
    const prefix = '日'.repeat(170) + 'A';
    expect(Buffer.from(droppedFileName(prefix + '🦀overflow'), 'base64url').toString()).toBe(prefix);
    expect(droppedFileName('報告.txt')).toBe(Buffer.from('報告.txt').toString('base64url'));
  });

  it('quotes a qualified POSIX path and emits only a paste followed by one space', () => {
    const path = base + "報告 ' notes.txt";
    expect(droppedFilePath(encoded(path), droppedFileReplyBytes)).toBe(path);
    const escaped = "'" + base + "報告 '\\'' notes.txt' ";
    expect(decoder.decode(droppedFilePaste(path, input(false)))).toBe(escaped);
    expect(decoder.decode(droppedFilePaste(path, input(true)))).toBe('\x1b[200~' + escaped + '\x1b[201~');
    expect(decoder.decode(droppedFilePaste(base + 'readme.txt', input(false)))).toBe("'" + base + "readme.txt' ");
    expect(() => droppedFilePaste('/tmp/' + "'".repeat(3000), input(false))).toThrow(ProtocolError);
  });

  it('refuses a path without exact ownership shape, controls, Unicode overrides or opaque reply fields', () => {
    for (const path of [base + '..', base + '...', base + 'x?', base + 'x\\y', base + '.soda-drop', base + 'x\n', base + 'x\u202e', base + '\ud800',
      base + 'x\x1b[201~', base + 'x/other', base + '日'.repeat(67), 'relative/' + base + 'x', '/tmp//state' + base + 'x',
      base.replace(id, id.toUpperCase()) + 'x', base.replace('dropped-files', 'other') + 'x']) {
      expect(() => droppedFilePath(encoded(path), droppedFileReplyBytes), path).toThrow(ProtocolError);
    }
    expect(() => droppedFilePath(JSON.stringify({ path: base + 'x', other: 1 }), droppedFileReplyBytes)).toThrow(ProtocolError);
    expect(() => droppedFilePath('{"path":"/else","p\\u0061th":' + JSON.stringify(base + 'x') + '}', droppedFileReplyBytes)).toThrow(ProtocolError);
    const complexRoot = '/tmp/drive: with a quote\'' + base.slice(4) + 'x';
    expect(droppedFilePath(encoded(complexRoot), droppedFileReplyBytes)).toBe(complexRoot);
    expect(() => droppedFilePath(encoded(base + 'x'), 4)).toThrow(ProtocolError);
  });

  it('limits a selection to eight files and 256 MiB in total, including empty picker files', () => {
    const empty = new File([], 'empty');
    expect(validateDroppedFiles([empty])).toEqual({files:[empty]});
    expect(validateDroppedFiles(Array(9).fill(empty))).toEqual({code:'dropped_file_multiple'});
    const big = new File(['x'], 'big'); Object.defineProperty(big, 'size', {value:droppedFileLimit});
    const small = new File(['x'], 'small');
    expect(validateDroppedFiles([big,small])).toEqual({code:'dropped_file_limit'});
    expect(decoder.decode(droppedFilePaste([base+'one',base+'two'], input(true))))
      .toBe("\x1b[200~'"+base+"one' '"+base+"two' \x1b[201~");
  });

  it('restores focus only for the same operation, revision, run and current owner', () => {
    expect(fileFocusRestorable(1,1,2,2,true,true,true)).toBe(true);
    expect(fileFocusRestorable(1,2,2,2,true,true,true)).toBe(false);
    expect(fileFocusRestorable(1,1,2,3,true,true,true)).toBe(false);
    expect(fileFocusRestorable(1,1,2,2,false,true,true)).toBe(false);
    expect(fileFocusRestorable(1,1,2,2,true,false,true)).toBe(false);
    expect(fileFocusRestorable(1,1,2,2,true,true,false)).toBe(false);
  });

  it('uses only fixed service error codes and treats unrecognized outcomes as unknown', () => {
    const error = (code: string) => JSON.stringify({ error: { code } });
    expect(droppedFileError(409, error('run_changed'))).toBe('input_discarded');
    expect(droppedFileError(408, error('dropped_file_timeout'))).toBe('dropped_file_timeout');
    expect(droppedFileError(429, error('dropped_file_busy'))).toBe('dropped_file_busy');
    expect(droppedFileError(500, error('dropped_file_busy'))).toBe('outcome_unknown');
    expect(droppedFileError(503, 'html')).toBe('outcome_unknown');
  });
});
