import {expect,it,vi} from 'vitest';
import {NativeComposition} from './native-composition';
import type {StoreAdapter} from '../adopted/packages/web/src/store/StoreAdapter';
import {domain,W,T,P} from '../tests/fixtures';
import {V} from '../tests/app-fixtures';
import {FD,fileScopeFixture,fileReadFixture} from '../tests/file-fixtures';
import {fileHash} from '../src/files';

const fixture=vi.hoisted(()=>({send:vi.fn(),status:vi.fn()}));
vi.mock('../src/client',()=>({OperationError:class extends Error {constructor(readonly code:string){super(code);}},Client:class {
 phase='ready';filesGeneration=1;connectionId='connection';statuses=new Map();
 enableGraphLimitNotices(){} fileSave(id:string,text:string){return fixture.send(id,text);}
 async fileRead(){throw new Error('readback unavailable');} fileStatus(id:string){return fixture.status(id);}
}}));
it('retains an accepted save across placement remount and revokes its lease on project ABA',async()=>{
 const composition=new NativeComposition({} as StoreAdapter,()=>null),doc=domain();
 doc.snapshot.workspaces[0]!.project_dir='/private/project';
 doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'builtin:workspace',view_id:'file',target:'tab',pane_id:P,placement:'right'});
 const internals=composition as unknown as {state:typeof doc;observeWorkspaceEditors:(value:typeof doc)=>void};
 internals.state=doc;const first=composition.workspaceEditor(W,T,V,'file',()=>{}),owner=first.owner;
 owner.sync(fileScopeFixture(),first.generation());const stamp=owner.beginRead('notes.txt');expect(owner.completeRead(stamp,fileReadFixture())).toBe(true);owner.edit('draft');
 let resolve!:(value:unknown)=>void,started!:()=>void;const began=new Promise<void>(r=>{started=r;});fixture.send.mockReset().mockImplementation(()=>new Promise(r=>{resolve=r;started();}));
 const saving=owner.save();await began;expect(fixture.send).toHaveBeenCalledTimes(1);first.release();
 doc.snapshot.workspaces[0]!.tabs[0]!.views[0]!.placement='left';internals.observeWorkspaceEditors(doc);
 const again=composition.workspaceEditor(W,T,V,'file',()=>{});expect(again.owner).toBe(owner);
 resolve({document_id:FD,path:'notes.txt',state:'saved',effect:'replaced',cleanup_incomplete:false,error:null,version:await fileHash('draft')});await saving;
 expect(again.owner.result?.receipt?.state).toBe('saved');expect(fixture.send).toHaveBeenCalledTimes(1);
 doc.snapshot.workspaces[0]!.project_dir='/other';internals.observeWorkspaceEditors(doc);
 doc.snapshot.workspaces[0]!.project_dir='/private/project';internals.observeWorkspaceEditors(doc);
 expect(again.owner.document).toBeNull();expect(again.owner.canSave).toBe(false);expect(fixture.send).toHaveBeenCalledTimes(1);
 again.release();composition.resetWorkspaceEditors();
});

it('checks a queued receipt after same-session reconnect without resending the save',async()=>{
 const composition=new NativeComposition({} as StoreAdapter,()=>null),doc=domain();
 doc.snapshot.workspaces[0]!.project_dir='/private/project';
 doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'builtin:workspace',view_id:'file',target:'tab',pane_id:P,placement:'right'});
 const internals=composition as unknown as {state:typeof doc;observeWorkspaceEditors:(value:typeof doc|null)=>void};internals.state=doc;
 const lease=composition.workspaceEditor(W,T,V,'file',()=>{}),owner=lease.owner;owner.sync(fileScopeFixture(),lease.generation());
 expect(owner.completeRead(owner.beginRead('notes.txt'),fileReadFixture())).toBe(true);owner.edit('draft');
 fixture.send.mockReset().mockResolvedValue({document_id:FD,path:'notes.txt',state:'queued',effect:'none',cleanup_incomplete:false,error:null,version:null});
 await owner.save();internals.observeWorkspaceEditors(null);internals.observeWorkspaceEditors(doc);
 fixture.status.mockReset().mockResolvedValue({document_id:FD,path:'notes.txt',state:'saved',effect:'replaced',cleanup_incomplete:false,error:null,version:await fileHash('draft')});
 expect(owner.canCheck).toBe(true);await owner.check();expect(owner.result?.receipt?.state).toBe('saved');
 expect(owner.document?.stale).toBe(true);expect(fixture.status).toHaveBeenCalledTimes(1);expect(fixture.send).toHaveBeenCalledTimes(1);
 lease.release();composition.resetWorkspaceEditors();
});

it('does not transfer a dirty document or a late receipt from project A into same-content project B',async()=>{
 const composition=new NativeComposition({} as StoreAdapter,()=>null),doc=domain();doc.snapshot.workspaces[0]!.project_dir='/private/project';
 doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'builtin:workspace',view_id:'file',target:'tab',pane_id:P,placement:'right'});
 const internals=composition as unknown as {state:typeof doc;observeWorkspaceEditors:(value:typeof doc)=>void};internals.state=doc;
 const lease=composition.workspaceEditor(W,T,V,'file',()=>{}),owner=lease.owner;owner.sync(fileScopeFixture(),lease.generation());
 expect(owner.completeRead(owner.beginRead('notes.txt'),fileReadFixture())).toBe(true);owner.edit('draft in A');
 let resolve!:(value:unknown)=>void,started!:()=>void;const began=new Promise<void>(r=>{started=r;});fixture.send.mockReset().mockImplementation(()=>new Promise(r=>{resolve=r;started();}));
 const saving=owner.save();await began;doc.snapshot.workspaces[0]!.project_dir='/project-B';internals.observeWorkspaceEditors(doc);
 expect(owner.document).toBeNull();resolve({document_id:FD,path:'notes.txt',state:'saved',effect:'replaced',cleanup_incomplete:false,error:null,version:await fileHash('draft in A')});await saving;
 expect(owner.result?.receipt?.state).toBe('saved');expect(owner.document).toBeNull();
 owner.sync({...fileScopeFixture(),project_dir:'/project-B'},lease.generation());
 expect(owner.completeRead(owner.beginRead('notes.txt'),{...fileReadFixture(),document_id:crypto.randomUUID()})).toBe(true);
 expect(owner.document?.scope.project_dir).toBe('/project-B');expect(owner.document?.draft).toBe('');expect(owner.canSave).toBe(false);expect(fixture.send).toHaveBeenCalledTimes(1);
 lease.release();composition.resetWorkspaceEditors();
});

it('lets an explicit forget release an unavailable unknown receipt without replaying it',async()=>{
 const {OperationError}=await import('../src/client');
 const composition=new NativeComposition({} as StoreAdapter,()=>null),doc=domain();doc.snapshot.workspaces[0]!.project_dir='/private/project';
 doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'builtin:workspace',view_id:'file',target:'tab',pane_id:P,placement:'right'});
 const internals=composition as unknown as {state:typeof doc};internals.state=doc;
 const lease=composition.workspaceEditor(W,T,V,'file',()=>{}),owner=lease.owner;owner.sync(fileScopeFixture(),lease.generation());
 expect(owner.completeRead(owner.beginRead('notes.txt'),fileReadFixture())).toBe(true);owner.edit('draft');
 fixture.send.mockReset().mockRejectedValue(new OperationError('outcome_unknown'));await owner.save();
 expect(owner.result?.phase).toBe('unknown');fixture.status.mockReset().mockRejectedValue(new OperationError('file_not_found'));
 await owner.check();expect(owner.result?.phase).toBe('unknown');expect(owner.canRead).toBe(false);
 owner.forgetResult();owner.clearDocument();expect(owner.canRead).toBe(true);
 expect(owner.completeRead(owner.beginRead('notes.txt'),{...fileReadFixture(),document_id:crypto.randomUUID()})).toBe(true);
 expect(fixture.send).toHaveBeenCalledTimes(1);lease.release();composition.resetWorkspaceEditors();
});

it('settles an unmounted save against its captured draft only',async()=>{
 const {OperationError}=await import('../src/client');
 for(const outcome of ['saved','newer','unknown'] as const){
  const composition=new NativeComposition({} as StoreAdapter,()=>null),doc=domain();doc.snapshot.workspaces[0]!.project_dir='/private/project';
  doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'builtin:workspace',view_id:'file',target:'tab',pane_id:P,placement:'right'});
  const internals=composition as unknown as {state:typeof doc};internals.state=doc;
  const lease=composition.workspaceEditor(W,T,V,'file',()=>{}),owner=lease.owner;owner.sync(fileScopeFixture(),lease.generation());
  expect(owner.completeRead(owner.beginRead('notes.txt'),fileReadFixture())).toBe(true);owner.edit('draft');
  const drafts:Record<string,{text:string;loaded:string;version:string}>={key:{text:'draft',loaded:'',version:fileReadFixture().version}};
  lease.trackDraft(drafts,'key',FD,{...drafts.key!});
  let resolve!:(value:unknown)=>void,reject!:(reason:unknown)=>void,started!:()=>void;
  const began=new Promise<void>(r=>{started=r;});fixture.send.mockReset().mockImplementation(()=>new Promise((r,j)=>{resolve=r;reject=j;started();}));
  const saving=owner.save();await began;lease.release();
  if(outcome==='newer')drafts.key={...drafts.key!,text:'newer draft'};
  if(outcome==='unknown')reject(new OperationError('outcome_unknown'));
  else resolve({document_id:FD,path:'notes.txt',state:'saved',effect:'replaced',cleanup_incomplete:false,error:null,version:await fileHash('draft')});
  await saving;
  if(outcome==='saved')expect(drafts.key).toBeUndefined();
  else expect(drafts.key?.text).toBe(outcome==='newer'?'newer draft':'draft');
  expect(fixture.send).toHaveBeenCalledTimes(1);composition.resetWorkspaceEditors();
 }
});
