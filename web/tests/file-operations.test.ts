import {afterEach,describe,it,expect,vi} from 'vitest';
import {createHash,randomUUID} from 'node:crypto';
import {FileOperations,type FileWriteTransport} from '../src/file-operations';
import {OperationError,type Phase} from '../src/client';
import {ProtocolError,type UUID} from '../src/protocol';
import type {FileWriteStatus,FileRead} from '../src/files';
import {fileScopeFixture,fileReadFixture,FD,FS,EMPTY_SHA} from './file-fixtures';
const hash=(text:string)=>createHash('sha256').update(text).digest('hex');
const tick=async()=>{for(let i=0;i<50;i++)await Promise.resolve();};
const barriers=new Set<()=>void>();
function held<T>(){let finish!:(v:T)=>void;const promise=new Promise<T>(resolve=>{finish=resolve;});const release=()=>finish(undefined as T);barriers.add(release);return {promise,resolve(value:T){barriers.delete(release);finish(value);}};}
function receipt(id=FD,state:'queued'|'saved'='queued',version=hash('new')):FileWriteStatus {return {document_id:id,path:'notes.txt',state,effect:state==='saved'?'replaced':'none',cleanup_incomplete:false,error:null,version:state==='saved'?version:null};}
class Transport implements FileWriteTransport {
 phase:Phase='ready';filesGeneration=1;saves:{id:UUID;text:string}[]=[];statuses:UUID[]=[];reads:{scope:UUID;path:string}[]=[];started=held<void>();
 save: (id:UUID,text:string)=>Promise<FileWriteStatus>=async id=>receipt(id);
 status:(id:UUID)=>Promise<FileWriteStatus>=async id=>receipt(id,'saved',hash(this.saves.at(-1)?.text??''));
 read:(scope:UUID,path:string,cancelled?:Promise<void>)=>Promise<FileRead>=async(_scope,path)=>{const text=this.saves.at(-1)?.text??'';return {...fileReadFixture(),document_id:randomUUID(),path,text,version:hash(text)};};
 fileSave(id:UUID,text:string){this.saves.push({id,text});this.started.resolve();return this.save(id,text);}
 fileStatus(id:UUID,_cancelled?:Promise<void>){this.statuses.push(id);return this.status(id);}
 fileRead(scope:UUID,path:string,cancelled?:Promise<void>){this.reads.push({scope,path});return this.read(scope,path,cancelled);}
}
const owners:FileOperations[]=[];
function fixture(readOnly=false){const transport=new Transport();let changes=0;const owner=new FileOperations(transport,()=>{changes++;},readOnly);owners.push(owner);owner.sync(fileScopeFixture(),1);const stamp=owner.beginRead('notes.txt');expect(owner.completeRead(stamp,fileReadFixture())).toBe(true);return {owner,transport,changes:()=>changes};}
afterEach(async()=>{const jobs=owners.splice(0).map(o=>o.dispose());for(const release of barriers)release();barriers.clear();await Promise.all(jobs);vi.restoreAllMocks();});
describe('one current draft and one known save observation',()=>{
 it('projects remote reads as read-only and never grants write or receipt operations',()=>{
  const f=fixture(true);
  expect(f.owner.document?.read.writable).toBe(false);
  expect(f.owner.canRead).toBe(true);
  expect(f.owner.canSave).toBe(false);
  expect(f.owner.canCheck).toBe(false);
  expect(()=>f.owner.edit('remote draft')).toThrow(new OperationError('unsupported'));
  expect(()=>f.owner.save()).toThrow(new OperationError('unsupported'));
  expect(()=>f.owner.check()).toThrow(new OperationError('unsupported'));
  expect(f.owner.document?.dirty).toBe(false);
  expect(f.transport.saves).toEqual([]);
  expect(f.transport.statuses).toEqual([]);
 });
 it('allows only dirty writable current documents and preserves exact plaintext edits',()=>{
  const f=fixture();expect(f.owner.canSave).toBe(false);expect(()=>f.owner.save()).toThrow(new OperationError('busy'));
  f.owner.edit('\ufeff日本語\r\n');expect(f.owner.document?.draft).toBe('\ufeff日本語\r\n');expect(f.owner.canSave).toBe(true);expect(()=>f.owner.edit('a\0b')).toThrow(ProtocolError);expect(f.transport.saves).toHaveLength(0);
  const stamp=f.owner.beginRead('notes.txt');f.owner.completeRead(stamp,{...fileReadFixture(),document_id:randomUUID(),writable:false});f.owner.edit('new');expect(f.owner.canSave).toBe(false);
 });
 it('submits once then verifies a saved receipt and reads a fresh ticket without replay',async()=>{
  const f=fixture();f.owner.edit('new');const saving=f.owner.save();expect(f.owner.locked).toBe(true);expect(()=>f.owner.save()).toThrow(OperationError);await saving;expect(f.transport.saves).toEqual([{id:FD,text:'new'}]);expect(f.owner.result?.receipt?.state).toBe('queued');expect(f.owner.locked).toBe(true);expect(()=>f.owner.edit('changed while saving')).toThrow(OperationError);
  await f.owner.check();expect(f.owner.result?.receipt?.state).toBe('saved');expect(f.owner.document?.draft).toBe('new');expect(f.owner.document?.read.document_id).not.toBe(FD);expect(f.owner.document?.dirty).toBe(false);expect(f.owner.document?.attempted).toBe(false);expect(f.transport.reads).toEqual([{scope:FS,path:'notes.txt'}]);expect(f.transport.saves).toHaveLength(1);
  f.owner.edit('next');expect(f.owner.canSave).toBe(true);
 });
 it('does not apply a delayed read over edits or a changed project lease',()=>{
  const f=fixture();let stamp=f.owner.beginRead('notes.txt');f.owner.edit('keep typing');expect(f.owner.completeRead(stamp,{...fileReadFixture(),document_id:randomUUID()})).toBe(false);expect(f.owner.document?.draft).toBe('keep typing');
  stamp=f.owner.beginRead('notes.txt');f.owner.sync({...fileScopeFixture(),scope_id:randomUUID(),project_dir:'/other'},2);expect(f.owner.completeRead(stamp,{...fileReadFixture(),document_id:randomUUID()})).toBe(false);expect(f.owner.document?.stale).toBe(true);expect(f.owner.document?.draft).toBe('keep typing');expect(f.owner.canSave).toBe(false);
 });
 it('rejects wrong read paths without replacing the current editor',()=>{
  const f=fixture();f.owner.edit('draft');const stamp=f.owner.beginRead('notes.txt');expect(()=>f.owner.completeRead(stamp,{...fileReadFixture(),path:'other'})).toThrow(ProtocolError);expect(f.owner.document?.draft).toBe('draft');f.owner.cancelRead();expect(f.owner.opening).toBe(false);
 });
 it('keeps draft and known results after project loss and can still check the original receipt',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.owner.sync(null,2);expect(f.owner.document?.draft).toBe('new');expect(f.owner.document?.stale).toBe(true);expect(f.owner.canCheck).toBe(true);await f.owner.check();expect(f.owner.result?.receipt?.state).toBe('saved');expect(f.transport.reads).toHaveLength(0);expect(f.owner.document?.draft).toBe('new');
 });
 it('keeps lost save responses unknown and uses manual status without resending',async()=>{
  const f=fixture();f.transport.save=async()=>{throw new OperationError('outcome_unknown');};f.owner.edit('new');await f.owner.save();expect(f.owner.result?.phase).toBe('unknown');expect(f.owner.document?.draft).toBe('new');expect(()=>f.owner.save()).toThrow(OperationError);await f.owner.check();expect(f.owner.result?.receipt?.state).toBe('saved');expect(f.transport.saves).toHaveLength(1);
 });
 it('keeps definitely rejected inputs without silently retrying an unconsumed ID',async()=>{
  const f=fixture();f.transport.save=async()=>{throw new OperationError('file_busy');};f.owner.edit('new');await f.owner.save();expect(f.owner.result?.phase).toBe('rejected');expect(f.owner.canSave).toBe(false);expect(f.owner.document?.draft).toBe('new');expect(f.owner.canRead).toBe(true);
  f.transport.status=async()=>({...receipt(),state:'idle'});await f.owner.check();expect(f.owner.result?.phase).toBe('rejected');expect(f.transport.saves).toHaveLength(1);
 });
 it('never claims a mismatched saved version or another document path as this save',async()=>{
  const f=fixture();f.transport.save=async()=>receipt(FD,'saved',EMPTY_SHA);f.owner.edit('new');await f.owner.save();expect(f.owner.result?.phase).toBe('unknown');expect(f.owner.result?.receipt).toBeNull();expect(f.transport.reads).toHaveLength(0);
  f.transport.status=async()=>({...receipt(FD,'saved',hash('new')),path:'other'});await f.owner.check();expect(f.owner.result?.phase).toBe('unknown');expect(f.owner.document?.draft).toBe('new');expect(f.transport.saves).toHaveLength(1);
 });
 it('preserves replaced cleanup failure separately from success and retains draft',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.transport.status=async()=>({...receipt(),state:'failed',effect:'replaced',cleanup_incomplete:true,error:'file_io'});await f.owner.check();expect(f.owner.result?.receipt).toMatchObject({state:'failed',effect:'replaced',cleanup_incomplete:true,error:'file_io'});expect(f.owner.document?.draft).toBe('new');expect(f.transport.reads).toHaveLength(0);f.owner.edit('another draft');expect(f.owner.canSave).toBe(false);
 });
 it('retains input after a post-save external update and requires an explicit choice before another save',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.transport.read=async(_scope,path)=>({...fileReadFixture(),document_id:randomUUID(),path,text:'external',version:hash('external')});await f.owner.check();expect(f.owner.document).toMatchObject({draft:'new',dirty:true,external:true});expect(f.owner.document?.read.text).toBe('external');expect(f.owner.canSave).toBe(false);f.owner.keepDraft();expect(f.owner.canSave).toBe(true);f.owner.discardDraft();expect(f.owner.document?.draft).toBe('external');expect(f.owner.document?.dirty).toBe(false);expect(f.transport.saves).toHaveLength(1);
 });
 it('does not downgrade known saved effect or repeatedly read back after a failed observation',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.transport.read=async()=>{throw new Error('PRIVATE_PATH');};await f.owner.check();expect(f.owner.result).toMatchObject({phase:'known',problem:'read_after_save_unavailable'});expect(f.owner.result?.receipt?.state).toBe('saved');await f.owner.check();expect(f.transport.reads).toHaveLength(1);
  f.transport.status=async()=>{throw new OperationError('file_not_found');};await f.owner.check();expect(f.owner.result?.phase).toBe('known');expect(f.owner.result?.receipt?.effect).toBe('replaced');expect(f.transport.saves).toHaveLength(1);
 });
 it('does not adopt old readback data after current scope changes',async()=>{
  const f=fixture(),readback=held<FileRead>();f.owner.edit('new');await f.owner.save();f.transport.read=()=>readback.promise;const checking=f.owner.check();await tick();expect(f.transport.reads).toHaveLength(1);f.owner.sync(null,2);readback.resolve({...fileReadFixture(),document_id:randomUUID(),text:'new',version:hash('new')});await checking;expect(f.owner.document?.read.document_id).toBe(FD);expect(f.owner.document?.draft).toBe('new');expect(f.owner.result?.receipt?.state).toBe('saved');
 });
 it('retains the known save record when an explicitly discarded editor closes',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.owner.clearDocument();f.owner.sync(null,2);expect(f.owner.document).toBeNull();expect(f.owner.result?.document_id).toBe(FD);await f.owner.check();expect(f.owner.result?.receipt?.state).toBe('saved');expect(f.transport.reads).toHaveLength(0);
 });
 it('ends unknown observation only explicitly and never makes the spent document eligible for resend',async()=>{
  const f=fixture();f.transport.save=async()=>{throw new TypeError('PRIVATE_NETWORK_DIAGNOSTIC');};f.owner.edit('new');await f.owner.save();expect(f.owner.result?.phase).toBe('unknown');expect(f.owner.result?.problem).toBe('unavailable');f.owner.forgetResult();expect(f.owner.result).toBeNull();expect(f.owner.canSave).toBe(false);expect(()=>f.owner.save()).toThrow(OperationError);const stamp=f.owner.beginRead('notes.txt');f.owner.completeRead(stamp,{...fileReadFixture(),document_id:randomUUID()});f.owner.edit('next');expect(f.owner.canSave).toBe(true);expect(f.transport.saves).toHaveLength(1);
 });
 it('owns pre-send hashing on disposal and never submits after the view was disposed',async()=>{
  const f=fixture();const digest=held<ArrayBuffer>();const spy=vi.spyOn(crypto.subtle,'digest').mockImplementationOnce(()=>digest.promise);
  try{f.owner.edit('new');const saving=f.owner.save();await tick();expect(spy).toHaveBeenCalledOnce();let done=false;const dispose=f.owner.dispose().then(()=>{done=true;});await tick();expect(done).toBe(false);const changes=f.changes();digest.resolve(Uint8Array.from(Buffer.from(hash('new'),'hex')).buffer);await saving;await dispose;expect(f.transport.saves).toHaveLength(0);expect(f.changes()).toBe(changes);}finally{spy.mockRestore();}
 });
 it('retains a sent promise through disposal without cancelling or replaying the save',async()=>{
  const f=fixture(),response=held<FileWriteStatus>();f.transport.save=()=>response.promise;f.owner.edit('new');const saving=f.owner.save();await f.transport.started.promise;let done=false;const disposal=f.owner.dispose().then(()=>{done=true;});await tick();expect(done).toBe(false);const changes=f.changes();response.resolve(receipt());await saving;await disposal;expect(f.transport.saves).toHaveLength(1);expect(f.owner.result).toBeNull();expect(f.changes()).toBe(changes);
 });
 it('rejects receipt regression and does not replace known terminal truth with contradictory status',async()=>{
  const f=fixture();f.owner.edit('new');await f.owner.save();f.transport.status=async()=>({...receipt(),state:'writing'});await f.owner.check();expect(f.owner.result?.receipt?.state).toBe('writing');f.transport.status=async()=>receipt();await f.owner.check();expect(f.owner.result?.phase).toBe('unknown');expect(f.owner.result?.receipt?.state).toBe('writing');
  f.transport.status=async()=>receipt(FD,'saved',hash('new'));await f.owner.check();f.transport.status=async()=>({...receipt(),state:'failed',error:'file_changed'});await f.owner.check();expect(f.owner.result?.phase).toBe('known');expect(f.owner.result?.receipt?.state).toBe('saved');expect(f.owner.result?.problem).toBe('protocol_error');
 });
 it('does not treat an idle receipt after an uncertain send as permission to resend',async()=>{
  const f=fixture();f.transport.save=async()=>{throw new OperationError('outcome_unknown');};f.owner.edit('new');await f.owner.save();f.transport.status=async()=>({...receipt(),state:'idle'});await f.owner.check();expect(f.owner.result).toMatchObject({phase:'unknown',receipt:{state:'idle'}});expect(f.owner.canSave).toBe(false);expect(f.transport.saves).toHaveLength(1);
 });
});


it('keeps pre-send target changes distinct from uncertain writes and never sends the old draft',async()=>{
 const f=fixture(),digest=held<ArrayBuffer>();const spy=vi.spyOn(crypto.subtle,'digest').mockImplementationOnce(()=>digest.promise);
 try{f.owner.edit('new');const saving=f.owner.save();await tick();expect(spy).toHaveBeenCalledOnce();f.owner.sync(null,2);digest.resolve(Uint8Array.from(Buffer.from(hash('new'),'hex')).buffer);await saving;expect(f.transport.saves).toHaveLength(0);expect(f.owner.result).toMatchObject({phase:'not_sent',problem:'target_changed'});expect(f.owner.document?.draft).toBe('new');expect(f.owner.document?.stale).toBe(true);}finally{spy.mockRestore();}
});
it('recognizes confirmed saved text without treating later edits as already saved when readback failed',async()=>{
 const f=fixture();f.owner.edit('new');await f.owner.save();f.transport.read=async()=>{throw new OperationError('unavailable');};await f.owner.check();expect(f.owner.document?.dirty).toBe(false);f.owner.edit('new unsaved edit');expect(f.owner.document?.dirty).toBe(true);await f.owner.check();expect(f.owner.document?.dirty).toBe(true);expect(f.owner.document?.draft).toBe('new unsaved edit');f.owner.discardDraft();expect(f.owner.document?.draft).toBe('new');expect(f.owner.document?.dirty).toBe(false);expect(f.transport.saves).toHaveLength(1);
});
it('does not start a reserved status request after disposal before its microtask',async()=>{
 const f=fixture();f.owner.edit('new');await f.owner.save();const checking=f.owner.check();const disposal=f.owner.dispose();await checking;await disposal;expect(f.transport.statuses).toHaveLength(0);expect(f.transport.reads).toHaveLength(0);expect(f.transport.saves).toHaveLength(1);
});
