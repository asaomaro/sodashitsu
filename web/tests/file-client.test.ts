import {afterEach,describe,it,expect} from 'vitest';
import {FileClient,type FileTransport} from '../src/file-client';
import {OperationError,type Phase} from '../src/client';
import {ProtocolError,type UUID} from '../src/protocol';
import type {FileScope,FileList,FileRead,FileSearch,FileSearchMode} from '../src/files';
import {FS,FD,fileScopeFixture,fileReadFixture} from './file-fixtures';
import {W} from './fixtures';
const W2='c0c0c0c0-c0c0-40c0-80c0-c0c0c0c0c0c0',S2='d0d0d0d0-d0d0-40d0-80d0-d0d0d0d0d0d0';
const context=()=>({id:W,project_dir:'/private/project'});
const listing=(path=''):FileList=>({path,entries:[{name:'notes.txt',kind:'file'}],limited:false,skipped:0});
const tick=async()=>{for(let i=0;i<50;i++)await Promise.resolve();};
const barriers=new Set<()=>void>();
function held<T>(){let finish!:(value:T)=>void;const promise=new Promise<T>(yes=>{finish=yes;});const release=()=>{finish(undefined as T);};barriers.add(release);return {promise,resolve(value:T){barriers.delete(release);finish(value);}};}
interface Call {kind:string;target:UUID;path?:string;cancelled:boolean}
class Transport implements FileTransport {
 phase:Phase='ready';filesGeneration=1;calls:Call[]=[];
 scope:()=>Promise<FileScope>=async()=>fileScopeFixture();
 list:(path:string)=>Promise<FileList>=async path=>listing(path);
 read:(path:string)=>Promise<FileRead>=async path=>({...fileReadFixture(),path});
 search:(path:string,query:string,mode:FileSearchMode)=>Promise<FileSearch>=async(path,_query,mode)=>({matches:[{path:path?path+'/notes.txt':'notes.txt',line:mode==='name'?null:1,snippet:mode==='name'?null:'example'}],limited:true,skipped:1});
 call(kind:string,target:UUID,path:string|undefined,cancelled?:Promise<void>){const call={kind,target,path,cancelled:false};this.calls.push(call);void cancelled?.then(()=>{call.cancelled=true;});}
 fileScope(workspace:UUID,cancelled?:Promise<void>){this.call('scope',workspace,undefined,cancelled);return this.scope();}
 fileList(scope:UUID,path:string,cancelled?:Promise<void>){this.call('list',scope,path,cancelled);return this.list(path);}
 fileRead(scope:UUID,path:string,cancelled?:Promise<void>){this.call('read',scope,path,cancelled);return this.read(path);}
 fileSearch(scope:UUID,path:string,query:string,mode:FileSearchMode,_caseSensitive:boolean,cancelled?:Promise<void>){this.call('search',scope,path,cancelled);return this.search(path,query,mode);}
}
const owners:FileClient[]=[];
function fixture(){const transport=new Transport();let changes=0;const owner=new FileClient(transport,()=>{changes++;});owners.push(owner);return {owner,transport,changes:()=>changes};}
afterEach(async()=>{const disposal=owners.splice(0).map(owner=>owner.dispose());for(const release of barriers)release();barriers.clear();await Promise.all(disposal);});
describe('one current project file explorer owner',()=>{
 it('bootstraps only an explicit visible project and never polls on unchanged focus or other workspace changes',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();expect(f.transport.calls.map(c=>c.kind)).toEqual(['scope','list']);expect(f.owner.listing?.entries[0]?.name).toBe('notes.txt');
  const generation=f.owner.generation;f.owner.view({...context(),label:'renamed'} as ReturnType<typeof context>,true);f.owner.observe([context(),{id:W2,project_dir:'/another'}]);await tick();expect(f.owner.generation).toBe(generation);expect(f.transport.calls).toHaveLength(2);
  f.owner.view({...context(),project_dir:null},true);await tick();expect(f.owner.available).toBe(false);expect(f.owner.scope).toBeNull();expect(f.transport.calls).toHaveLength(2);expect(()=>f.owner.read('notes.txt')).toThrow(new OperationError('unavailable'));
  f.owner.view(context(),false);await tick();expect(f.transport.calls).toHaveLength(2);
 });
 it('rejects a missing explicit PJ instead of inferring it from cwd',()=>{
  const f=fixture();expect(()=>f.owner.view({id:W,cwd:'/inferred'} as unknown as ReturnType<typeof context>,true)).toThrow(ProtocolError);expect(f.transport.calls).toHaveLength(0);
 });
 it('holds at most one actual read and replaces queued intentions without accumulating old work',async()=>{
  const f=fixture(),old=held<FileList>();f.transport.list=()=>old.promise;f.owner.view(context(),true);await tick();
  for(let i=0;i<20;i++)f.owner.search('',`query ${i}`,'name',true);f.owner.read('notes.txt');await tick();expect(f.transport.calls).toHaveLength(2);expect(f.transport.calls[1]?.cancelled).toBe(true);
  old.resolve(listing('stale'));await tick();expect(f.transport.calls.map(c=>c.kind)).toEqual(['scope','list','read']);expect(f.owner.document?.path).toBe('notes.txt');expect(f.owner.listing).toBeNull();expect(f.owner.waiting).toBe(false);
 });
 it('sees project ABA on every state publication and rejects an old delayed document',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();const old=held<FileRead>();f.transport.read=()=>old.promise;f.owner.read('old.txt');await tick();const generation=f.owner.generation;
  f.owner.observe([{...context(),project_dir:'/project-b'}]);f.owner.observe([context()]);f.transport.scope=async()=>({...fileScopeFixture(),scope_id:S2});await tick();expect(f.owner.generation).toBe(generation+2);expect(f.transport.calls.filter(c=>c.kind==='scope')).toHaveLength(1);
  old.resolve({...fileReadFixture(),path:'old.txt'});await tick();expect(f.owner.document).toBeNull();expect(f.owner.scope?.scope_id).toBe(S2);expect(f.transport.calls.filter(c=>c.kind==='scope')).toHaveLength(2);expect(f.owner.problem).toBeNull();
 });
 it('invalidates deleted workspaces without falling back to a different project',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();f.owner.observe([{id:W2,project_dir:'/unrelated'}]);await tick();expect(f.owner.context).toBeNull();expect(f.owner.scope).toBeNull();expect(f.owner.available).toBe(false);expect(f.transport.calls).toHaveLength(2);
 });
 it('rejects a scope reply bound to another workspace or explicit project and does not retry by itself',async()=>{
  const f=fixture();f.transport.scope=async()=>({...fileScopeFixture(),workspace_id:W2});f.owner.view(context(),true);await tick();expect(f.owner.problem).toBe('protocol_error');expect(f.owner.scope).toBeNull();expect(f.transport.calls).toHaveLength(1);await tick();expect(f.transport.calls).toHaveLength(1);
  f.transport.scope=async()=>({...fileScopeFixture(),project_dir:'/wrong'});f.owner.refresh();await tick();expect(f.owner.problem).toBe('protocol_error');expect(f.transport.calls).toHaveLength(2);
  f.transport.scope=async()=>fileScopeFixture();f.owner.refresh();await tick();expect(f.owner.scope?.scope_id).toBe(FS);expect(f.owner.listing).not.toBeNull();
 });
 it('drops responses from an old connection and starts the current project only after old work settles',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();const old=held<FileRead>();f.transport.read=()=>old.promise;f.owner.read('notes.txt');await tick();f.transport.phase='offline';f.transport.filesGeneration++;f.owner.view(context(),true);expect(f.owner.available).toBe(false);
  f.transport.phase='ready';f.owner.view(context(),true);await tick();expect(f.transport.calls.filter(c=>c.kind==='scope')).toHaveLength(1);old.resolve(fileReadFixture());await tick();expect(f.owner.document).toBeNull();expect(f.transport.calls.filter(c=>c.kind==='scope')).toHaveLength(2);
 });
 it('binds search results to their explicit query path and mode while keeping valid old documents',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();f.owner.read('notes.txt');await tick();f.owner.search('folder','example','text',false);await tick();expect(f.owner.results).toMatchObject({path:'folder',query:'example',mode:'text',caseSensitive:false,limited:true,skipped:1});expect(f.owner.document?.document_id).toBe(FD);
  f.transport.search=async()=>({matches:[{path:'other/notes.txt',line:null,snippet:null}],limited:false,skipped:0});f.owner.search('folder','notes','name',true);await tick();expect(f.owner.problem).toBe('protocol_error');expect(f.owner.results?.query).toBe('example');
 });
 it('bounds retained results and returns immutable copies rather than exposing the transport arrays',async()=>{
  const f=fixture(),source=listing();f.transport.list=async()=>source;f.owner.view(context(),true);await tick();source.entries[0]!.name='mutated';source.entries.push({name:'extra',kind:'file'});expect(f.owner.listing?.entries).toEqual([{name:'notes.txt',kind:'file'}]);expect(()=>{(f.owner.listing!.entries[0] as {name:string}).name='forged';}).toThrow(TypeError);
  f.transport.list=async()=>({...listing(),entries:Array(2001).fill({name:'x',kind:'file'})});f.owner.list('');await tick();expect(f.owner.problem).toBe('protocol_error');expect(f.owner.listing?.entries).toHaveLength(1);
 });
 it('shows fixed failures without leaking arbitrary exception text or retrying failed work',async()=>{
  const f=fixture();f.transport.list=async()=>{throw new Error('PRIVATE_INTERNAL_PATH');};f.owner.view(context(),true);await tick();expect(f.owner.problem).toBe('unavailable');expect(f.transport.calls).toHaveLength(2);await tick();expect(f.transport.calls).toHaveLength(2);
  f.transport.list=async()=>{throw new OperationError('file_stale');};f.owner.list('');await tick();expect(f.owner.problem).toBe('file_stale');expect(f.owner.waiting).toBe(false);
 });
 it('stops observing a cancelled read but owns it until actual settlement',async()=>{
  const f=fixture();f.owner.view(context(),true);await tick();const old=held<FileRead>();f.transport.read=()=>old.promise;f.owner.read('notes.txt');await tick();f.owner.cancel();await tick();expect(f.owner.waiting).toBe(false);expect(f.transport.calls.at(-1)?.cancelled).toBe(true);
  old.resolve(fileReadFixture());await tick();expect(f.owner.document).toBeNull();expect(f.owner.problem).toBeNull();
 });
 it('closes and disposes idempotently without late adoption notifications or followup IO',async()=>{
  const f=fixture(),old=held<FileScope>();f.transport.scope=()=>old.promise;f.owner.view(context(),true);await tick();f.owner.view(null,false);let settled=false;const disposal=f.owner.dispose().then(()=>{settled=true;});const again=f.owner.dispose();await tick();expect(settled).toBe(false);expect(f.transport.calls[0]?.cancelled).toBe(true);const changes=f.changes();old.resolve(fileScopeFixture());await disposal;await again;expect(f.owner.scope).toBeNull();expect(f.owner.listing).toBeNull();expect(f.changes()).toBe(changes);expect(f.transport.calls).toHaveLength(1);f.owner.view(context(),true);expect(f.owner.available).toBe(false);
 });
});
