import {describe,it,expect} from 'vitest';
import {createHash} from 'node:crypto';
import {FILE_TEXT_BYTES,FILE_SMALL_BYTES,FILE_LARGE_BYTES,fileBody,fileJSON,filePath,fileText,fileQuery,fileScope,fileList,fileRead,fileSearch,fileWriteStatus,fileHash,verifiedFileRead,fileErrorCode,type FileRequest} from '../src/files';
import {ProtocolError} from '../src/protocol';
import {W} from './fixtures';
import {FS,FD,EMPTY_SHA,fileScopeFixture,fileReadFixture,fileStatusFixture} from './file-fixtures';
describe('current file values and wire contract',()=>{
 it('uses the exact six current request shapes with explicit nulls and no old aliases',()=>{
  const cases:FileRequest[]=[{kind:'scope',workspace_id:W},{kind:'list',scope_id:FS,path:''},{kind:'read',scope_id:FS,path:'notes.txt'},{kind:'search',scope_id:FS,path:'',query:'日本語',mode:'name',case_sensitive:false},{kind:'save',document_id:FD,text:''},{kind:'status',document_id:FD}];
  for(const value of cases){const {kind,...body}=value;expect(JSON.parse(fileBody(value))).toEqual(body);expect(kind).toBeTruthy();}
  expect(fileScope(fileScopeFixture())).toEqual(fileScopeFixture());expect(fileRead(fileReadFixture())).toEqual(fileReadFixture());
  for(const value of [{...fileScopeFixture(),root:'/forged'},Object.values(fileScopeFixture()),{...fileScopeFixture(),project_dir:null},{...fileScopeFixture(),expires_at:0}])expect(()=>fileScope(value)).toThrow(ProtocolError);
  for(const value of [{...fileReadFixture(),document_id:'old-1'},{...fileReadFixture(),writable:undefined},{...fileReadFixture(),scope_id:FS}])expect(()=>fileRead(value)).toThrow(ProtocolError);
  expect(()=>fileBody({...cases[0],scope_id:FS} as FileRequest)).toThrow(ProtocolError);
 });
 it('bounds decoded UTF8 bytes and preserves BOM CRLF empty text and control text without normalization',()=>{
  expect(fileText('\ufeff日本語\r\n')).toBe('\ufeff日本語\r\n');expect(fileText('')).toBe('');
  expect(fileText('日'.repeat(Math.floor(FILE_TEXT_BYTES/3)))).toHaveLength(Math.floor(FILE_TEXT_BYTES/3));
  for(const value of ['日'.repeat(Math.floor(FILE_TEXT_BYTES/3)+1),'x'.repeat(FILE_TEXT_BYTES+1),'a\0b','\ud800'])expect(()=>fileText(value)).toThrow(ProtocolError);
  const raw=fileBody({kind:'save',document_id:FD,text:'\u0001'.repeat(FILE_TEXT_BYTES)});expect(raw.length).toBeGreaterThan(2*1024*1024);expect(raw.length).toBeLessThan(FILE_LARGE_BYTES);expect(fileJSON(raw)).toMatchObject({document_id:FD});
  expect(fileQuery('日'.repeat(85))).toHaveLength(85);for(const query of ['','日'.repeat(86),'a\0b'])expect(()=>fileQuery(query)).toThrow(ProtocolError);
 });
 it('rejects traversal links to managed names and oversized path structure before sending',()=>{
  for(const path of ['', '/root','a//b','a/../b','a/./b','a\\b','a:b','a\nb','.GiT/config','.soda-tmp-owned/data',Array(65).fill('x').join('/'),'x'.repeat(4097)])expect(()=>filePath(path)).toThrow(ProtocolError);
  expect(filePath('',true)).toBe('');expect(filePath('日本語/a.txt')).toBe('日本語/a.txt');
 });
 it('checks directory-first unique byte ordering and bounded listing names',()=>{
  const valid={path:'',entries:[{name:'folder',kind:'directory'},{name:'\ue000',kind:'file'},{name:'\u{10000}',kind:'file'}],limited:true,skipped:2};expect(fileList(valid)).toEqual(valid);
  for(const entries of [[valid.entries[1],valid.entries[0]],[valid.entries[2],valid.entries[1]],[valid.entries[0],{name:'folder',kind:'file'}],[{name:'x'.repeat(256),kind:'file'}],[{name:'link',kind:'symlink'}]])expect(()=>fileList({...valid,entries})).toThrow(ProtocolError);
  expect(()=>fileList({...valid,entries:Array.from({length:2001},(_,i)=>({name:String(i),kind:'file'}))})).toThrow(ProtocolError);
  expect(()=>fileList({...valid,skipped:2001})).toThrow(ProtocolError);
 });
 it('requires paired nullable search fields and bounded matches lines snippets and skipped counts',()=>{
  const result={matches:[{path:'notes.txt',line:1,snippet:'日本語'}],limited:false,skipped:0};expect(fileSearch(result)).toEqual(result);
  expect(fileSearch({...result,matches:[{path:'notes.txt',line:null,snippet:null}]}).matches[0]?.line).toBeNull();
  for(const match of [{path:'notes.txt',line:1},{path:'notes.txt',line:0,snippet:''},{path:'notes.txt',line:null,snippet:''},{path:'notes.txt',line:1,snippet:'日'.repeat(167)}])expect(()=>fileSearch({...result,matches:[match]})).toThrow(ProtocolError);
  expect(()=>fileSearch({...result,matches:Array(101).fill(result.matches[0])})).toThrow(ProtocolError);expect(()=>fileSearch({...result,skipped:5001})).toThrow(ProtocolError);
 });
 it('keeps real effect cleanup and uncertainty separate in write receipts',()=>{
  expect(fileWriteStatus(fileStatusFixture())).toEqual(fileStatusFixture());expect(fileWriteStatus(fileStatusFixture('saved')).version).toBe(EMPTY_SHA);
  const failed={...fileStatusFixture(),state:'failed',effect:'replaced',cleanup_incomplete:true,error:'file_io'};expect(fileWriteStatus(failed).cleanup_incomplete).toBe(true);
  expect(fileWriteStatus({...failed,state:'unknown',error:'file_result_unknown'}).effect).toBe('replaced');
  expect(fileWriteStatus({...failed,state:'cancelled',effect:'none',error:'file_cancelled'}).state).toBe('cancelled');
  for(const value of [{...fileStatusFixture('saved'),cleanup_incomplete:true},{...fileStatusFixture('saved'),effect:'none'},{...failed,effect:'unknown'},{...failed,error:null},{...failed,state:'unknown'},{...fileStatusFixture(),error:undefined},{...fileStatusFixture(),state:{idle:null}}])expect(()=>fileWriteStatus(value)).toThrow(ProtocolError);
 });
 it('rejects decoded duplicate keys finite grammar and per-surface JSON budgets',()=>{
  for(const raw of ['{"document_id":1,"\\u0064ocument_id":2}','{"x":1,}','{"x":1e999}','{"x":"\\ud800"}'])expect(()=>fileJSON(raw)).toThrow(ProtocolError);
  expect(()=>fileJSON('[[[[0]]]]',FILE_SMALL_BYTES)).toThrow(ProtocolError);
  expect(()=>fileJSON(JSON.stringify(Array(20001).fill(0)))).toThrow(ProtocolError);
  expect(()=>fileJSON('{}'+' '.repeat(FILE_SMALL_BYTES),FILE_SMALL_BYTES)).toThrow(ProtocolError);
  expect(fileJSON('{"text":"\\r\\n"}',FILE_SMALL_BYTES)).toEqual({text:'\r\n'});
 });
 it('verifies SHA256 against actual bytes and rejects a read whose version belongs to different text',async()=>{
  expect(await fileHash('')).toBe(EMPTY_SHA);
  for(const text of ['日本語\r\n','日本語\n','\ufeff日本語\r\n']){
   const version=createHash('sha256').update(text).digest('hex');expect((await verifiedFileRead({...fileReadFixture(),text,version})).text).toBe(text);
  }
  await expect(verifiedFileRead({...fileReadFixture(),text:'different'})).rejects.toThrow(ProtocolError);
 });
 it('accepts only fixed status-matched error envelopes',()=>{
  expect(fileErrorCode(409,'{"error":{"code":"file_changed"}}')).toBe('file_changed');expect(fileErrorCode(401,'{"error":{"code":"authentication_required"}}')).toBe('unauthorized');
  for(const [status,raw] of [[409,'{"error":{"code":"file_internal"}}'],[500,'{"error":{"code":"file_changed"}}'],[400,'{"error":{"message":"private path"}}'],[404,'{"error":{"code":"not_found"}}']] as const)expect(()=>fileErrorCode(status,raw)).toThrow(ProtocolError);
 });
});
