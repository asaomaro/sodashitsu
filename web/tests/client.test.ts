import { savedSummarySettings } from '../src/agent-summary';
import {FS,FD,fileScopeFixture,fileReadFixture,fileStatusFixture} from './file-fixtures';
import {FILE_SMALL_BYTES,FILE_LARGE_BYTES,FILE_TEXT_BYTES} from '../src/files';
import {createHash} from 'node:crypto';
import {appCatalogFixture,rawAppOperationFixture,publicOperationsFixture,appSelectionFixture,I,V} from './app-fixtures';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Client, LoginHttpError, OperationError, type Hooks, type Socket } from '../src/client';
import { desktopAgentTarget, type DesktopAgentTarget } from '../src/desktop-agent-target';
import { commit, domain, emptyDocument, C, header, P, R, rows, T, W } from './fixtures';
import { TerminalModel, ProtocolError, type PaneStatus } from '../src/protocol';
import { extensionCandidate, extensionRecord, extensionRow } from './extension-fixtures';
import { registrationSourceFixture, registrationRecordFixture } from './registration-fixtures';
import { previewHelperProbe } from '../src/preview';
import { graphArrangement, localGraph } from '../src/agent-graph';
import { forkLaunch, forkNotice, forkPreview, forkProgress, forkWorktreeLaunch, forkWorktreePreview } from '../src/agent-fork';
import { graphHistory, graphRunPacket, type GraphRunUpdate } from '../src/graph-history';
import { graphForkOrigins } from '../src/graph-fork-origins';
import { graphRevisionPacket, graphRevisionSubscription, type GraphRevisionState, type GraphRevisionUpdate } from '../src/graph-revision';
import { clipboardChunkBytes } from '../src/clipboard-image';
import { NativeImageInput } from '../candidate/native-file-input';
import { NativeKeyboardInput } from '../candidate/native-keyboard-input';
import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { KeyboardEventLike } from '@sodashitsu/client-core';
import { nativeConnection } from '../candidate/native-connection';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import type { InputGate } from '@sodashitsu/client-core';
import { pasteInput } from '../src/keyboard';
interface Sent { id:number;method:string;params?:Record<string,unknown> }
class FakeSocket implements Socket {
  readyState=1;onmessage:Socket['onmessage']=null;onclose:Socket['onclose']=null;onerror:Socket['onerror']=null;
  sent:Sent[]=[];closed=false;
  handler:(value:Sent)=>void=()=>{};
  send(raw:string){const value=JSON.parse(raw) as Sent;this.sent.push(value);this.handler(value);}
  close(){this.closed=true;this.readyState=3;}
  frame(value:unknown){this.onmessage?.(new MessageEvent('message',{data:JSON.stringify(value)}));}
  reply(id:number,result:unknown){this.frame({id,result});}
  drop(){this.onclose?.(new CloseEvent('close'));}
}
const tick=async()=>{for(let i=0;i<50;i++)await Promise.resolve();};
const clients:Client[]=[];
afterEach(()=>{for(const c of clients.splice(0))c.dispose();vi.useRealTimers();});
function fixture(scoped=false, target?: DesktopAgentTarget){
  const sockets:FakeSocket[]=[], notices:string[]=[], phases:string[]=[], rendered:unknown[]=[];
  let inputReply=true, status:PaneStatus={pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null};
  const fetches:{path:string;init:RequestInit|undefined}[]=[];
  let sleep: (ms:number)=>Promise<void>=async()=>{};
  let http:(path:string,init?:RequestInit)=>Response|Promise<Response>=path=>Response.json(path.endsWith('/status')?status:{authenticated:true});
  const hooks:Hooks={phase:v=>phases.push(v),state:()=>{},status:()=>{},notice:v=>notices.push(v),render:async s=>{rendered.push(s);return true;}};
  let physical: object | null = {};
  const c=new Client(hooks,{
    ...(scoped ? { binding: () => physical } : {}),
    fetch:(async(path,init)=>{fetches.push({path:String(path),init});return http(String(path),init);}) as typeof fetch,
    sleep:ms=>sleep(ms),socket:()=>{
      const s=new FakeSocket();s.handler=value=>{
        if(value.method==='pane_ack')return;
        if(value.method==='pane_input'&&!inputReply)return;
        queueMicrotask(()=>{
          if(value.method==='state_read')s.reply(value.id,domain());
          else if(value.method==='pane_subscribe'){
            s.frame(header());s.frame(rows());s.frame(commit());s.reply(value.id,{subscribed:true});
          } else if(value.method==='pane_input') {
            const b64=String(value.params!.data_base64);s.reply(value.id,{accepted_bytes:Buffer.from(b64,'base64url').length});
          } else s.reply(value.id,value.method==='pane_unsubscribe'?{unsubscribed:true}:{pong:true});
        });
      };sockets.push(s);return s;
    },
  }, target);clients.push(c);
  return {c,sockets,notices,phases,rendered,fetches,hooks,
    setBinding:(value:object|null)=>{physical=value;},
    setHttp:(value:typeof http)=>{http=value;},setSleep:(value:typeof sleep)=>{sleep=value;},setInputReply:(v:boolean)=>{inputReply=v;},setStatus:(v:PaneStatus)=>{status=v;},
    async ready(){await c.start();sockets.at(-1)!.frame({event:'welcome',connection_id:C});await tick();expect(c.phase).toBe('ready');},
    async selected(){await this.ready();await c.view([P],P);await tick();},
  };
}

it('preserves incremental snapshots for an embedded renderer', async () => {
 const f=fixture();await f.ready();const resets:boolean[]=[];
 const mount=await f.c.observeEmbeddedTerminal(P,R,()=>true,async (snapshot,current)=>{resets.push(snapshot.reset);return current();});
 const socket=f.sockets[0]!;socket.frame(header('2','1'));socket.frame(rows([],'2'));socket.frame(commit('2'));await tick();
 expect(resets).toEqual([true,false]);mount.release();
});

it('passes login method and preserves the actual HTTP status and retry header', async () => {
  const f=fixture();
  await f.c.authenticate('001234567890','otp');
  expect(JSON.parse(String(f.fetches.at(-1)!.init!.body))).toEqual({token:'001234567890',method:'otp'});
  await f.c.authenticate('token');
  expect(JSON.parse(String(f.fetches.at(-1)!.init!.body))).toEqual({token:'token'});
  f.setHttp(() => new Response('limited', {status:429,headers:{'Retry-After':'42'}}));
  await expect(f.c.authenticate('123456','totp')).rejects.toMatchObject({status:429,retryAfter:'42'} satisfies Partial<LoginHttpError>);
});

it('does not turn a malformed worktree create receipt into a definite failure', async () => {
  const f=fixture();await f.ready();
  const connection=f.c.transferConnection();
  f.setHttp(() => Response.json({status:'created',workspace_id:W}));
  await expect(f.c.worktree({op:'create',workspace_id:W,branch:'topic',expected_revision:'revision'},connection,()=>true))
    .rejects.toMatchObject({code:'worktree_outcome_unknown'});
  const sent=f.fetches.at(-1)!;
  expect(sent.path).toBe('/api/v1/worktree-management');
  expect((sent.init!.headers as Record<string,string>)['Soda-Connection-Id']).toBe(C);
  f.setHttp(() => Response.json({error:{code:'origin_or_host_rejected'}},{status:403}));
  await expect(f.c.worktree({op:'create',workspace_id:W,branch:'topic',expected_revision:'revision'},connection,()=>true))
    .rejects.toMatchObject({code:'forbidden'});
});

it('normalizes removal rejection and distinguishes removed close unknown', async () => {
  const f=fixture(); await f.ready(); const connection=f.c.transferConnection();
  const request={op:'remove',workspace_id:W,path:'/tmp/w',force:false,expected_revision:'proof'} as const;
  f.setHttp(()=>Response.json({status:'rejected',code:'dirty'},{status:409}));
  await expect(f.c.worktree(request,connection,()=>true)).rejects.toMatchObject({code:'worktree_dirty'});
  f.setHttp(()=>Response.json({status:'rejected',code:'locked'},{status:409}));
  await expect(f.c.worktree(request,connection,()=>true)).rejects.toMatchObject({code:'worktree_locked'});
  f.setHttp(()=>Response.json({status:'removed_close_unknown',path:'/tmp/w'},{status:503}));
  await expect(f.c.worktree(request,connection,()=>true)).rejects.toMatchObject({code:'worktree_removed_close_unknown'});
  f.setHttp(()=>Response.json({status:'outcome_unknown',path:'/tmp/w'},{status:503}));
  await expect(f.c.worktree(request,connection,()=>true)).rejects.toMatchObject({code:'worktree_remove_outcome_unknown'});
});

function graphFixture() {
  return {workspaces: [{workspace_id: W, label: '作業先', group_id: null, tabs: [{
    tab_id: T, label: '同じ名前', panes: [{pane_id: P, label: null, kind: 'terminal', run_id: R,
      agent: 'claude', subagents: {count: 0, count_incomplete: false}}],
  }]}]};
}

const forkSource = { workspace_id: W, pane_id: P, run_id: R };
const forkOperation = {
  operation_id: C,
  child: { workspace_id: W, pane_id: '00000000-0000-4000-8000-000000000101', run_id: '00000000-0000-4000-8000-000000000102' },
};

it('rejects non-current fork response shapes and wrong child identities', () => {
  expect(forkPreview({status: 'available', engine: 'claude', session_head: 'aabbcc11', preview_id: C})).toEqual({status: 'available', engine: 'claude', session_head: 'aabbcc11', preview_id: C});
  expect(forkPreview({status: 'available', engine: 'codex', session_head: 'aabbcc11', preview_id: C})).toEqual({status: 'available', engine: 'codex', session_head: 'aabbcc11', preview_id: C});
  expect(forkPreview({status:'available',engine:'muse',session_head:'aabbcc11',preview_id:C})).toEqual({status:'available',engine:'muse',session_head:'aabbcc11',preview_id:C});
  expect(forkPreview({status:'available',engine:'copilot',session_head:'aabbcc11',preview_id:C})).toEqual({status:'available',engine:'copilot',session_head:'aabbcc11',preview_id:C});
  expect(()=>forkPreview({status:'available',engine:'agy',session_head:'aabbcc11',preview_id:C})).toThrow(ProtocolError);
  for (const value of [{status: 'available', engine: 'claude', session_head: 'AABBCC11', preview_id: C},
    {status: 'available', session_head: 'aabbcc11', preview_id: C},
    {status: 'available', engine: 'other', session_head: 'aabbcc11', preview_id: C},
    {status: 'unavailable', reason: {no_agent: null}}, {status: 'available', engine: 'codex', session_head: '12345678', preview_id: C, child: {}}]) {
    expect(() => forkPreview(value)).toThrow(ProtocolError);
  }
  const receipt = { status: 'launched', ...forkOperation };
  expect(forkLaunch(receipt, forkSource)).toEqual(receipt);
  expect(forkLaunch({status: 'outcome_unknown', operation_id: C, child: null}, forkSource)).toMatchObject({child: null});
  expect(forkLaunch({status: 'unavailable', reason: 'name_unavailable'}, forkSource)).toEqual({status: 'unavailable', reason: 'name_unavailable'});
  expect(() => forkLaunch({status: 'unavailable', reason: 'other_name_failure'}, forkSource)).toThrow(ProtocolError);
  for (const child of [null, {...receipt.child, pane_id: P}, {...receipt.child, run_id: R},
    {...receipt.child, pane_id: R}, {...receipt.child, run_id: receipt.child.pane_id}, {...receipt.child, workspace_id: T}]) {
    expect(() => forkLaunch({...receipt, child}, forkSource)).toThrow(ProtocolError);
  }
  for (const operation_id of [P, W, receipt.child.run_id]) {
    expect(() => forkLaunch({...receipt, operation_id}, forkSource)).toThrow(ProtocolError);
  }
  const ready = {status: 'ready', ...forkOperation};
  expect(forkProgress(ready, forkOperation)).toEqual({status: 'ready'});
  for (const value of [{...ready, operation_id: T}, {...ready, child: forkSource}, {...ready, reason: null},
    {...ready, status: 'failed'}, {...ready, status: 'failed', reason: 'unknown'}]) {
    expect(() => forkProgress(value, forkOperation)).toThrow(ProtocolError);
  }
});

const worktreeBranch = 'feature/new';
const worktreePath = '/soda/worktrees/repo/feature-new';
const worktreeRevision = 'A'.repeat(43);
const worktreeGit = { repo_root: '/repo', repo_name: 'repo', suggested_branch: 'worktree/quiet-valley-1234', dirty_count: 0,
  branch_exists: false, target_occupied: false, target_path: worktreePath, checkout_revision: worktreeRevision };
const worktreePreview = { status: 'available', session_head: 'aabbcc11', preview_id: C, first_notice_available: true, git: worktreeGit };
const worktreeChild = { ...forkOperation.child, workspace_id: T };
const worktreeReceipt = { status: 'checkout_created', operation_id: C, worktree_path: worktreePath,
  fork: { status: 'launched', operation_id: C, child: worktreeChild } };

it('checks worktree preview modes, strict Git reasons and receipt identities', () => {
  const suggested = { ...worktreePreview, first_notice_available: null, git: { ...worktreeGit, branch_exists: null, target_occupied: null,
    target_path: null, checkout_revision: null, dirty_count: null } };
  expect(forkWorktreePreview(suggested)).toMatchObject({ checkout: null, dirty_count: null });
  expect(forkWorktreePreview(worktreePreview, worktreeBranch)).toMatchObject({ dirty_count: 0,
    repo_root: '/repo', first_notice_available: true, checkout: { branch: worktreeBranch, target_path: worktreePath } });
  expect(() => forkWorktreePreview({ ...worktreePreview, first_notice_available: null }, worktreeBranch)).toThrow(ProtocolError);
  expect(() => forkWorktreePreview({ ...suggested, first_notice_available: true })).toThrow(ProtocolError);
  expect(() => forkWorktreePreview(worktreePreview)).toThrow(ProtocolError);
  expect(() => forkWorktreePreview(suggested, worktreeBranch)).toThrow(ProtocolError);
  expect(() => forkWorktreePreview({status: 'unavailable', reason: 'branch_exists'}, worktreeBranch)).toThrow(ProtocolError);
  expect(() => forkWorktreePreview({ ...worktreePreview, git: { ...worktreeGit, checkout_revision: 'B'.repeat(43) } }, worktreeBranch))
    .toThrow(ProtocolError);
  expect(forkWorktreeLaunch(worktreeReceipt, forkSource, worktreePath)).toEqual(worktreeReceipt);
  expect(forkWorktreeLaunch({ ...worktreeReceipt, fork: { status: 'unavailable', reason: 'name_unavailable' } }, forkSource, worktreePath))
    .toMatchObject({ status: 'checkout_created', worktree_path: worktreePath, fork: { status: 'unavailable', reason: 'name_unavailable' } });
  for (const changed of [
    { ...worktreeReceipt, worktree_path: '/other' },
    { ...worktreeReceipt, fork: { ...worktreeReceipt.fork, operation_id: R } },
    { ...worktreeReceipt, fork: { ...worktreeReceipt.fork, child: forkOperation.child } },
    { ...worktreeReceipt, fork: { ...worktreeReceipt.fork, child: { ...worktreeChild, run_id: W } } },
  ]) expect(() => forkWorktreeLaunch(changed, forkSource, worktreePath)).toThrow(ProtocolError);
});

it('sends only the current worktree preview and never retransmits a started checkout', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, normal = socket.handler;
  const requests: Sent[] = [];
  socket.handler = request => request.method.startsWith('agent_fork_worktree_') ? requests.push(request) : normal(request);
  let selected = true;
  const preview = f.c.previewForkWorktree(forkSource, worktreeBranch, () => selected);
  await tick();
  expect(requests[0]).toMatchObject({ method: 'agent_fork_worktree_preview', params: { ...forkSource, branch: worktreeBranch } });
  socket.reply(requests[0]!.id, worktreePreview);
  const checked = await preview;
  if (checked.status !== 'available' || !checked.checkout) throw new Error('expected explicit branch preview');
  const sent = vi.fn();
  const connection = f.c.localManagementConnection();
  const receipt = f.c.startForkWorktree(forkSource, checked.preview_id, checked.checkout, () => selected, connection, sent);
  await tick();
  expect(requests[1]).toMatchObject({ method: 'agent_fork_worktree_start', params: { ...forkSource, preview_id: C,
    branch: worktreeBranch, checkout_revision: worktreeRevision } });
  expect(requests[1]!.params).not.toHaveProperty('first_notice');
  expect(sent).toHaveBeenCalledOnce();
  selected = false;
  socket.reply(requests[1]!.id, worktreeReceipt);
  expect(await receipt).toEqual(worktreeReceipt);
  await expect(f.c.startForkWorktree(forkSource, checked.preview_id, checked.checkout, () => selected, connection, sent))
    .rejects.toMatchObject({ code: 'stale_connection' });
  expect(requests).toHaveLength(2);
  expect(sent).toHaveBeenCalledOnce();
  f.c.dispose();
});

it('requests a selected first notice and reads only the exact recorded worktree operation', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, normal = socket.handler;
  const requests: Sent[] = [];
  socket.handler = request => request.method.startsWith('agent_fork_') ? requests.push(request) : normal(request);
  const checked = forkWorktreePreview(worktreePreview, worktreeBranch);
  if (checked.status !== 'available' || !checked.checkout) throw new Error('expected explicit branch preview');
  const current = f.c.localManagementConnection();
  const receipt = f.c.startForkWorktree(forkSource, checked.preview_id, checked.checkout, current, current, vi.fn(), true);
  await tick();
  expect(requests[0]).toMatchObject({ method: 'agent_fork_worktree_start', params: { ...forkSource, first_notice: true } });
  socket.reply(requests[0]!.id, worktreeReceipt);
  expect(await receipt).toEqual(worktreeReceipt);

  const operation = { operation_id: C, child: worktreeChild };
  const status = f.c.forkNoticeStatus(operation, current);
  await tick();
  expect(requests[1]).toMatchObject({ method: 'agent_fork_notice_status', params: { operation_id: C, ...worktreeChild } });
  socket.reply(requests[1]!.id, { ...operation, status: 'skipped', reason: 'unsafe_path' });
  expect(await status).toEqual({ status: 'skipped', reason: 'unsafe_path' });
  for (const status of ['off', 'waiting', 'sent', 'partial', 'outcome_unknown']) {
    expect(forkNotice({ ...operation, status }, operation)).toEqual({ status });
  }
  for (const wrong of [
    { ...operation, status: 'sent', reason: 'not_written' },
    { ...operation, operation_id: T, status: 'sent' },
    { ...operation, child: forkOperation.child, status: 'sent' },
    { ...operation, child: { ...worktreeChild, run_id: R }, status: 'sent' },
    { ...operation, status: 'skipped', reason: 'unknown' },
    { ...operation, status: 'waiting', text: 'private' },
  ]) expect(() => forkNotice(wrong, operation)).toThrow(ProtocolError);
});

it.each(['notice', 'readiness'] as const)('isolates invalid and delayed %s replies from the connection and other reads', async kind => {
  vi.useFakeTimers();
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, normal = socket.handler;
  const requests: Sent[] = [];
  socket.handler = request => request.method.startsWith('agent_fork_') ? requests.push(request) : normal(request);
  const current = f.c.localManagementConnection();
  const notice = (valid: () => boolean) => f.c.forkNoticeStatus(forkOperation, valid);
  const readiness = (valid: () => boolean) => f.c.forkStatus(forkOperation, valid);
  const affected = kind === 'notice' ? notice : readiness;
  const other = kind === 'notice' ? readiness : notice;
  const affectedStatus = kind === 'notice' ? 'sent' : 'ready';
  const otherStatus = kind === 'notice' ? 'ready' : 'sent';
  const status = other(current);
  const invalid = affected(current).catch(error => error);
  await tick();
  const methods = ['agent_fork_status', 'agent_fork_notice_status'];
  expect(requests.map(row => row.method)).toEqual(kind === 'notice' ? methods : [...methods].reverse());
  socket.reply(requests[1]!.id, { ...forkOperation, status: affectedStatus, reason: 'unexpected' });
  expect(await invalid).toBeInstanceOf(ProtocolError);
  socket.reply(requests[0]!.id, { ...forkOperation, status: otherStatus });
  expect(await status).toEqual({ status: otherStatus });

  const timedOut = affected(current).catch(error => error);
  await tick();
  await vi.advanceTimersByTimeAsync(5100);
  expect(await timedOut).toMatchObject({ code: 'unavailable' });
  socket.reply(requests[2]!.id, { ...forkOperation, status: affectedStatus });
  const next = other(current);
  await tick();
  socket.reply(requests[3]!.id, { ...forkOperation, status: otherStatus });
  expect(await next).toEqual({ status: otherStatus });
  expect(current()).toBe(true);
  expect(socket.readyState).toBe(1);

  let owns = true;
  const retired = affected(() => owns).catch(error => error);
  await tick();
  owns = false;
  socket.reply(requests[4]!.id, { ...forkOperation, status: affectedStatus });
  expect(await retired).toMatchObject({ code: 'stale_connection' });
  expect(requests).toHaveLength(5);
});

it('guards a queued fork by current source but keeps a sent fork associated with the physical connection', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, original = socket.handler;
  const pending: Sent[] = [];
  socket.handler = command => command.method.startsWith('agent_fork_') ? pending.push(command) : original(command);
  let selected = true;
  const sameConnection = f.c.localManagementConnection();
  const sent = vi.fn();
  let release!: () => void;
  f.setSleep(() => new Promise<void>(resolve => { release = resolve; }));
  const cancelled = f.c.startFork(forkSource, C, () => selected, sameConnection, sent).catch(error => error);
  await tick();
  selected = false;
  release();
  expect(await cancelled).toMatchObject({code: 'stale_connection'});
  expect(pending).toHaveLength(0);
  expect(sent).not.toHaveBeenCalled();

  f.setSleep(async () => {});
  selected = true;
  const started = f.c.startFork(forkSource, C, () => selected, sameConnection, sent);
  await tick();
  expect(pending).toHaveLength(1);
  const start = pending[0]!;
  expect(start).toMatchObject({method: 'agent_fork_start', params: {...forkSource, preview_id: C}});
  expect(sent).toHaveBeenCalledOnce();
  selected = false;
  await f.c.refreshState();
  socket.reply(start.id, {status: 'launched', ...forkOperation});
  expect(await started).toMatchObject({status: 'launched', ...forkOperation});
  const status = f.c.forkStatus(forkOperation, sameConnection);
  await tick();
  expect(pending[1]).toMatchObject({method: 'agent_fork_status', params: {operation_id: C, ...forkOperation.child}});
  socket.reply(pending[1]!.id, {...forkOperation, status: 'awaiting_input'});
  expect(await status).toEqual({status: 'awaiting_input'});
  f.c.dispose();
  await expect(f.c.forkStatus(forkOperation, sameConnection)).rejects.toMatchObject({code: 'stale_connection'});

  const remote = fixture(true);
  await remote.ready();
  const remoteSocket = remote.sockets[0]!, remoteOriginal = remoteSocket.handler;
  let remotePreview: Sent | undefined;
  remoteSocket.handler = command => {
    if (command.method === 'agent_fork_preview') { remotePreview = command; return; }
    remoteOriginal(command);
  };
  const remoteConn = remote.c.summaryConnection();
  const remoteCall = remote.c.previewFork(forkSource, remoteConn);
  await tick();
  expect(remotePreview).toMatchObject({method: 'agent_fork_preview', params: forkSource});
  remoteSocket.reply(remotePreview!.id, {status: 'available', session_head: '11111111', preview_id: C, engine: 'codex'});
  await expect(remoteCall).resolves.toMatchObject({status: 'available', session_head: '11111111', preview_id: C, engine: 'codex'});
  remote.c.dispose();
  await expect(remote.c.previewFork(forkSource, remoteConn)).rejects.toMatchObject({code: 'stale_connection'});
});

it('retries only a busy, read-only fork preview while its source and socket are current', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, original = socket.handler;
  const previewRequests: Sent[] = [];
  socket.handler = command => {
    if (command.method !== 'agent_fork_preview') { original(command); return; }
    previewRequests.push(command);
    queueMicrotask(() => {
      if (previewRequests.length === 2) socket.reply(command.id, {status: 'available', engine: 'claude', session_head: 'aabbcc11', preview_id: C});
      else socket.frame({id: command.id, error: {code: 'capacity'}});
    });
  };
  const sleeps: number[] = [];
  let selected = true, expire = false;
  f.setSleep(async ms => {
    sleeps.push(ms);
    if (ms === 300 && expire) selected = false;
  });
  await expect(f.c.previewFork(forkSource, () => selected)).resolves.toEqual({status: 'available', engine: 'claude', session_head: 'aabbcc11', preview_id: C});
  expect(sleeps.filter(ms => ms === 300)).toHaveLength(1);
  expect(previewRequests).toHaveLength(2);
  expire = true;
  await expect(f.c.previewFork(forkSource, () => selected)).rejects.toMatchObject({code: 'stale_connection'});
  expect(previewRequests).toHaveLength(3);
  expect(socket.sent.some(command => command.method === 'agent_fork_start')).toBe(false);
});

it('decodes exact local graph identities and distinguishes a known zero from no report', () => {
  const valid = graphFixture();
  expect(localGraph(valid)).toEqual(valid.workspaces);
  expect(localGraph({workspaces: []})).toEqual([]);
  const row = valid.workspaces[0]!.tabs[0]!.panes[0]!;
  for (const invalid of [
    {...row, kind: 'app'}, {...row, run_id: null}, {...row, pane_id: T},
    {...row, agent: 'code'}, {...row, subagents: {count: 257, count_incomplete: false}},
  ]) {
    const value = graphFixture();
    const tab = value.workspaces[0]!.tabs[0]!;
    expect(() => localGraph({workspaces: [{...value.workspaces[0], tabs: [{...tab, panes: [invalid]}]}]}))
      .toThrow(ProtocolError);
  }
  const excessive = graphFixture();
  const tab = excessive.workspaces[0]!.tabs[0]!;
  tab.panes = [...Array(65)].map(() => ({...row, pane_id: crypto.randomUUID()}));
  expect(() => localGraph(excessive)).toThrow(ProtocolError);
});

it('validates a named physical agent independently of reported kind and uses request time', () => {
  const valid = graphFixture();
  const pane = valid.workspaces[0]!.tabs[0]!.panes[0]!;
  const named = { id: crypto.randomUUID(), kind: 'muse', name: 'worker', expires_at: 1234, fresh_for_ms: 50 };
  const graph = (agent: unknown) => ({workspaces: [{...valid.workspaces[0], tabs: [{...valid.workspaces[0]!.tabs[0], panes: [{...pane, named_agent: agent}]}]}]});
  expect(localGraph(graph(named), 100)[0]!.tabs[0]!.panes[0]!.named_agent).toMatchObject({name:'worker', kind:'muse', deadline:150});
  for (const bad of [null, {...named, id:pane.pane_id}, {...named, name:'INVALID'}, {...named, fresh_for_ms:0}, {...named, expires_at:Number.MAX_SAFE_INTEGER+1}, {...named, extra:true}])
    expect(() => localGraph(graph(bad), 100)).toThrow(ProtocolError);
});

it('adopts only the newest local graph request and does not use a remote scope', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, original = socket.handler;
  const pending: Sent[] = [];
  socket.handler = command => command.method === 'graph_read' ? pending.push(command) : original(command);
  let version = 1;
  const old = f.c.graphLocal(() => version === 1).catch(error => error);
  await tick();
  version = 2;
  const latest = f.c.graphLocal(() => version === 2);
  await tick();
  expect(pending).toHaveLength(2);
  expect(pending.every(command => command.params === undefined)).toBe(true);
  socket.reply(pending[1]!.id, graphFixture());
  expect(await latest).toEqual(graphFixture().workspaces);
  socket.reply(pending[0]!.id, {bad: 'retired result'});
  expect(await old).toMatchObject({code: 'stale_connection'});
  expect(f.c.phase).toBe('ready');

  const remote = fixture(true);
  await remote.ready();
  await expect(remote.c.graphLocal(() => true)).rejects.toMatchObject({code: 'stale_connection'});
  expect(remote.sockets[0]!.sent.some(command => command.method === 'graph_read')).toBe(false);
});

it('serializes settings requests and respects the graph panel that owns each request', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, original = socket.handler;
  const pending: Sent[] = [];
  socket.handler = command => command.method.startsWith('graph_links_') ? pending.push(command) : original(command);
  let generation = 1;
  const savedOnOldPanel = f.c.graphLinkSettings(() => generation === 1,
    { base_revision: 0, operations: [{ op: 'pause_all', paused: true }] }).catch(error => error);
  await tick();
  expect(pending.map(command => command.method)).toEqual(['graph_links_update']);
  generation = 2;
  const cancelled = f.c.graphLinkSettings(() => generation === 2).catch(error => error);
  generation = 3;
  const current = f.c.graphLinkSettings(() => generation === 3);
  await f.c.refreshState(() => true);
  expect(pending).toHaveLength(1);
  socket.reply(pending[0]!.id, { not: 'decoded by the retired panel' });
  expect(await savedOnOldPanel).toMatchObject({ code: 'stale_connection' });
  expect(await cancelled).toMatchObject({ code: 'stale_connection' });
  await tick();
  expect(pending.map(command => command.method)).toEqual(['graph_links_update', 'graph_links_get']);
  const fresh = { revision: 1, paused: true, links: [] };
  socket.reply(pending[1]!.id, fresh);
  expect(await current).toEqual(fresh);
  expect(f.c.phase).toBe('ready');

  const remote = fixture(true);
  await remote.ready();
  await expect(remote.c.graphLinkSettings(() => true)).rejects.toMatchObject({ code: 'stale_connection' });
  expect(remote.sockets[0]!.sent.some(command => command.method.startsWith('graph_links_'))).toBe(false);
});

function graphFired(subscription: string, sequence = '0') {
  return {
    event: 'graph_fired',
    subscription_id: subscription,
    sequence,
    run: { link_id: P, at_ms: 12, result: 'sent', text: '現在の結果' },
  };
}

function holdGraphSubscriptions(
  socket: FakeSocket,
  methods = ['graph_history_watch', 'graph_history_unwatch'],
): Sent[] {
  const pending: Sent[] = [], original = socket.handler;
  socket.handler = command => {
    if (methods.includes(command.method)) pending.push(command);
    else original(command);
  };
  return pending;
}

function graphRevisionChanged(subscription: string, state: GraphRevisionState) {
  return { event: 'graph_settings_changed', subscription_id: subscription, state };
}

it('uses the same bounded graph revision facts in the registration and events', () => {
  const state = { kind: 'current', revision: Number.MAX_SAFE_INTEGER } as const;
  expect(graphRevisionSubscription({ subscription_id: R, state })).toEqual({ subscription: R, state });
  expect(graphRevisionPacket(graphRevisionChanged(R, state), 4096)).toEqual({ subscription: R, state });
  expect(graphRevisionSubscription({ subscription_id: R, state: { kind: 'unread' } }))
    .toEqual({ subscription: R, state: { kind: 'unread' } });
  for (const invalid of [
    { kind: 'unread', revision: 0 }, { kind: 'readback_required', revision: 0 },
    { kind: 'current', revision: -1 }, { kind: 'current', revision: Number.MAX_SAFE_INTEGER + 1 },
    { kind: 'current', revision: '3' }, { kind: 'current', revision: 2.5 }, { kind: 'wrong' },
  ]) expect(() => graphRevisionSubscription({ subscription_id: R, state: invalid })).toThrow(ProtocolError);
  expect(() => graphRevisionPacket(graphRevisionChanged(R, state), 4097)).toThrow(ProtocolError);
  expect(graphRevisionPacket({ event: 'graph_fired' }, 256)).toBeNull();
});

it('retires the graph revision subscription before restarting and ignores old or premature facts', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, pending = holdGraphSubscriptions(socket, ['graph_settings_watch', 'graph_settings_unwatch']);
  const previous = vi.fn(), next: GraphRevisionUpdate[] = [];
  const stop = f.c.watchGraphRevision(() => true, previous);
  await tick();
  expect(pending.map(job => job.method)).toEqual(['graph_settings_watch']);
  stop();
  const close = f.c.watchGraphRevision(() => true, update => next.push(update));
  await f.c.refreshState();
  expect(pending).toHaveLength(1);
  socket.frame(graphRevisionChanged(R, { kind: 'current', revision: 1 }));
  socket.reply(pending[0]!.id, { subscription_id: R, state: { kind: 'unread' } });
  await tick();
  expect(pending[1]).toMatchObject({ method: 'graph_settings_unwatch', params: { subscription_id: R } });
  socket.reply(pending[1]!.id, { completed: true });
  await tick();
  expect(pending[2]).toMatchObject({ method: 'graph_settings_watch' });
  socket.frame(graphRevisionChanged(T, { kind: 'current', revision: 2 }));
  socket.reply(pending[2]!.id, { subscription_id: T, state: { kind: 'current', revision: 3 } });
  socket.frame(graphRevisionChanged(R, { kind: 'current', revision: 4 }));
  socket.frame(graphRevisionChanged(T, { kind: 'readback_required' }));
  socket.frame(graphRevisionChanged(T, { kind: 'current', revision: 3 }));
  await tick();
  expect(previous).not.toHaveBeenCalled();
  expect(next).toEqual([
    { kind: 'current', revision: 3 }, { kind: 'readback_required' }, { kind: 'current', revision: 3 },
  ]);
  close();
  await tick();
  expect(pending[3]).toMatchObject({ method: 'graph_settings_unwatch', params: { subscription_id: T } });
  socket.reply(pending[3]!.id, { completed: true });
});

it('reports only the current graph revision authority error and rejects scoped sockets', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, pending = holdGraphSubscriptions(socket, ['graph_settings_watch']);
  const retired = vi.fn(), current = vi.fn();
  const stop = f.c.watchGraphRevision(() => true, retired);
  await tick();
  stop();
  f.c.watchGraphRevision(() => true, current);
  socket.frame({ id: pending[0]!.id, error: { code: 'authentication_required' } });
  await tick();
  socket.frame({ id: pending[1]!.id, error: { code: 'authentication_required' } });
  await tick();
  expect(retired).not.toHaveBeenCalled();
  expect(current).toHaveBeenCalledExactlyOnceWith({ kind: 'authentication_required' });

  const remote = fixture(true);
  await remote.ready();
  const listener = vi.fn();
  remote.c.watchGraphRevision(() => true, listener);
  expect(listener).toHaveBeenCalledExactlyOnceWith({ kind: 'unavailable' });
  expect(remote.sockets[0]!.sent.some(job => job.method === 'graph_settings_watch')).toBe(false);
});

it('keeps the physical connection through a retired revision registration and removal timeout', async () => {
  vi.useFakeTimers();
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!;
  const pending = holdGraphSubscriptions(socket, ['graph_settings_watch', 'graph_settings_unwatch']);
  const retired = vi.fn(), current = vi.fn();
  const stop = f.c.watchGraphRevision(() => true, retired);
  await tick();
  stop();
  const close = f.c.watchGraphRevision(() => true, current);
  await vi.advanceTimersByTimeAsync(5100);
  expect(socket.readyState).toBe(1);
  expect(current).toHaveBeenCalledWith({ kind: 'unavailable' });
  expect(retired).not.toHaveBeenCalled();
  expect(pending).toHaveLength(1);
  await f.c.refreshState();
  socket.reply(pending[0]!.id, { subscription_id: R, state: { kind: 'current', revision: 5 } });
  await tick();
  expect(pending[1]).toMatchObject({ method: 'graph_settings_unwatch', params: { subscription_id: R } });
  await vi.advanceTimersByTimeAsync(5100);
  expect(socket.readyState).toBe(1);
  expect(pending).toHaveLength(2);
  await f.c.refreshState();
  socket.reply(pending[1]!.id, { completed: true });
  await tick();
  expect(pending[2]).toMatchObject({ method: 'graph_settings_watch' });
  socket.reply(pending[2]!.id, { subscription_id: T, state: { kind: 'current', revision: 7 } });
  await tick();
  expect(current).toHaveBeenLastCalledWith({ kind: 'current', revision: 7 });
  expect(retired).not.toHaveBeenCalled();
  close();
});

it('reports a slow current revision watch and accepts its late registration on the same socket', async () => {
  vi.useFakeTimers();
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, current = vi.fn();
  const pending = holdGraphSubscriptions(socket, ['graph_settings_watch']);
  f.c.watchGraphRevision(() => true, current);
  await tick();
  await vi.advanceTimersByTimeAsync(5100);
  expect(socket.readyState).toBe(1);
  expect(current).toHaveBeenCalledExactlyOnceWith({ kind: 'unavailable' });
  await f.c.refreshState();
  socket.reply(pending[0]!.id, { subscription_id: R, state: { kind: 'unread' } });
  await tick();
  expect(current).toHaveBeenLastCalledWith({ kind: 'unread' });
});

it('validates the same row for live graph results and history while keeping the full sequence', () => {
  const packet = graphFired(R, '18446744073709551615');
  const run = graphHistory({ runs: [packet.run] }, P)[0];
  expect(graphRunPacket(packet, 256)).toEqual({
    kind: 'fired', link: P, subscription: R, sequence: 18446744073709551615n, run,
  });
  expect(graphRunPacket(graphFired(R), 256)).toMatchObject({ sequence: 0n });
  expect(graphRunPacket({ event: 'graph_history_gap', subscription_id: R }, 256)).toEqual({ kind: 'gap', subscription: R });
  for (const invalid of [
    { ...packet, sequence: '18446744073709551616' }, { ...packet, sequence: '-1' },
    { ...packet, sequence: '00' }, { ...packet, sequence: 0 }, { ...packet, extra: true },
    { ...packet, run: { ...packet.run, at_ms: 8_640_000_000_000_001 } },
    { ...packet, run: { ...packet.run, text: '🏠'.repeat(201) } },
    { ...packet, run: { ...packet.run, reason: 'busy' } },
    { event: 'graph_history_gap', subscription_id: '00000000-0000-0000-0000-000000000000' },
  ]) expect(() => graphRunPacket(invalid, 256)).toThrow(ProtocolError);
  expect(() => graphRunPacket(packet, 4097)).toThrow(ProtocolError);
  expect(graphRunPacket({ event: 'state_changed' }, 256)).toBeNull();
});

it('unwatches the retired graph ID before opening a replacement and keeps ordinary requests moving', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, pending = holdGraphSubscriptions(socket);
  const old: GraphRunUpdate[] = [], current: GraphRunUpdate[] = [];
  const first = f.c.watchGraphRuns(() => true, update => old.push(update));
  await tick();
  expect(pending.map(job => job.method)).toEqual(['graph_history_watch']);
  first();
  const second = f.c.watchGraphRuns(() => true, update => current.push(update));
  await f.c.refreshState();
  expect(pending).toHaveLength(1);
  socket.reply(pending[0]!.id, { subscription_id: R });
  socket.frame(graphFired(R, '10'));
  await tick();
  expect(pending).toHaveLength(2);
  expect(pending[1]).toMatchObject({ method: 'graph_history_unwatch', params: { subscription_id: R } });
  socket.reply(pending[1]!.id, { completed: true });
  await tick();
  expect(pending).toHaveLength(3);
  expect(pending[2]).toMatchObject({ method: 'graph_history_watch' });
  socket.reply(pending[2]!.id, { subscription_id: T });
  socket.frame(graphFired(R, '11'));
  socket.frame(graphFired(T, '9007199254740993'));
  socket.frame(graphFired(T, '9007199254740993'));
  socket.frame(graphFired(T, '9007199254740992'));
  await tick();
  expect(old).toEqual([]);
  expect(current).toEqual([
    { kind: 'ready' }, { kind: 'fired', link: P, run: { atMs: 12, result: 'sent', preview: '現在の結果' } },
  ]);
  second();
  await tick();
  expect(pending[3]).toMatchObject({ method: 'graph_history_unwatch', params: { subscription_id: T } });
  socket.reply(pending[3]!.id, { completed: true });
});

it('resubscribes after the current gap and ignores the old ID and scoped connections', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, pending = holdGraphSubscriptions(socket);
  const updates: GraphRunUpdate[] = [];
  const dispose = f.c.watchGraphRuns(() => true, update => updates.push(update));
  await tick();
  socket.reply(pending[0]!.id, { subscription_id: R });
  socket.frame({ event: 'graph_history_gap', subscription_id: T });
  socket.frame({ event: 'graph_history_gap', subscription_id: R });
  socket.frame(graphFired(R, '4'));
  await tick();
  expect(updates).toEqual([{ kind: 'ready' }, { kind: 'gap' }]);
  expect(pending.map(job => job.method)).toEqual(['graph_history_watch', 'graph_history_watch']);
  socket.reply(pending[1]!.id, { subscription_id: T });
  socket.frame(graphFired(T, '5'));
  await tick();
  expect(updates.map(update => update.kind)).toEqual(['ready', 'gap', 'ready', 'fired']);
  dispose();
  await tick();
  socket.frame({ id: pending[2]!.id, error: { code: 'not_found' } });
  await tick();
  expect(f.c.phase).toBe('ready');

  const remote = fixture(true);
  await remote.ready();
  const listener = vi.fn();
  remote.c.watchGraphRuns(() => true, listener);
  expect(listener).toHaveBeenCalledExactlyOnceWith({ kind: 'unavailable' });
  expect(remote.sockets[0]!.sent.some(job => job.method === 'graph_history_watch')).toBe(false);
});

it.each(['watch', 'unwatch'])('replaces the connection when graph %s was sent and its reply is lost', async method => {
  vi.useFakeTimers();
  const f = fixture();
  await f.ready();
  const old = f.sockets[0]!, pending = holdGraphSubscriptions(old);
  const retired = vi.fn(), replacement = vi.fn();
  const dispose = f.c.watchGraphRuns(() => true, retired);
  await tick();
  if (method === 'unwatch') {
    old.reply(pending[0]!.id, { subscription_id: R });
    await tick();
  }
  dispose();
  f.c.watchGraphRuns(() => true, replacement);
  await tick();
  expect(pending.map(job => job.method)).toEqual(method === 'watch'
    ? ['graph_history_watch'] : ['graph_history_watch', 'graph_history_unwatch']);
  await vi.advanceTimersByTimeAsync(5001);
  await tick();
  expect(old.closed).toBe(true);
  expect(f.sockets).toHaveLength(2);
  expect(pending).toHaveLength(method === 'watch' ? 1 : 2);
  old.frame(graphFired(R));
  await tick();
  if (method === 'watch') expect(retired).not.toHaveBeenCalled();
  else expect(retired).toHaveBeenCalledExactlyOnceWith({ kind: 'ready' });
  expect(replacement).not.toHaveBeenCalled();
});

describe('desktop agent terminal target', () => {
  const target = { workspace_id: W, pane_id: P, run_id: R };

  it('accepts a single exact launch and distinguishes unrelated fragments from an invalid target', () => {
    const launch = `#soda-native-agent=${W}&pane=${P}&run=${R}`;
    expect(desktopAgentTarget(launch)).toEqual(target);
    expect(desktopAgentTarget('#other')).toBeUndefined();
    expect(desktopAgentTarget(`${launch}&run=${R}`)).toBeNull();
    expect(desktopAgentTarget(`#soda-native-agent=${W}&pane=${P}`)).toBeNull();
    expect(desktopAgentTarget('#soda-native-agent')).toBeNull();
  });

  it('keeps an unrelated workspace and a superseded run off the subscription wire', async () => {
    for (const altered of [{ ...target, workspace_id: C }, { ...target, run_id: C }]) {
      const f = fixture(false, altered);
      f.hooks.inlineImages = true;
      await f.selected();
      const socket = f.sockets[0]!;
      await expect(f.c.view([C], C)).rejects.toMatchObject({ code: 'invalid_input' });
      expect(socket.sent.some(command => command.method === 'pane_subscribe')).toBe(false);
      expect(f.rendered).toEqual([]);
      expect(() => f.c.input(P, Uint8Array.of(1))).toThrow(new OperationError('not_running'));
    }
  });

  it('withdraws the target before a queued subscription can be sent', async () => {
    const f = fixture(false, target);
    f.hooks.inlineImages = true;
    await f.ready();
    let release!: () => void;
    f.setSleep(() => new Promise<void>(resolve => { release = resolve; }));
    const selecting = f.c.view([P], P);
    await tick();
    const socket = f.sockets[0]!;
    expect(release).toBeTypeOf('function');
    socket.frame({ event: 'state_changed', state: emptyDocument() });
    await tick();
    release();
    await selecting;
    expect(socket.sent.filter(command => command.method.startsWith('pane_'))).toEqual([]);
  });

  it('releases an already painted run as soon as its workspace stops owning it', async () => {
    const f = fixture(false, target);
    f.hooks.inlineImages = true;
    await f.selected();
    const socket = f.sockets[0]!;
    expect(socket.sent.find(command => command.method === 'pane_subscribe')?.params).toEqual({ pane_id: P, run_id: R, inline_images: true });
    socket.frame({ event: 'state_changed', state: emptyDocument() });
    await tick();
    expect(() => f.c.input(P, Uint8Array.of(1))).toThrow(new OperationError('not_running'));
    expect(socket.sent.find(command => command.method === 'pane_unsubscribe')?.params).toEqual({ pane_id: P });
  });

  it('delivers graphics from the fixed current run and keeps input bound to that run', async () => {
    const f = fixture(false, target); f.hooks.inlineImages = true; await f.ready();
    const socket = f.sockets[0]!, normal = socket.handler;
    const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg==';
    socket.handler = request => {
      if (request.method !== 'pane_subscribe') return normal(request);
      queueMicrotask(() => {
        socket.frame(header()); socket.frame(rows());
        socket.frame({ ...commit(), graphics: { assets: [{ id: '1', cols: 2, rows: 1, data: png }],
          rows: [{ key: 'normal', spans: [{ image: '1', column: 0, length: 2, x: 0, y: 0 }] }] } });
        socket.reply(request.id, { subscribed: true });
      });
    };
    await f.c.view([P], P); await tick();
    expect(socket.sent.find(command => command.method === 'pane_subscribe')?.params)
      .toEqual({ pane_id: P, run_id: R, inline_images: true });
    expect(f.rendered).toHaveLength(1);
    expect((f.rendered[0] as { graphics: { assets: Map<string, { data: string }> } }).graphics.assets.get('1')?.data).toBe(png);
    f.c.input(P, Uint8Array.of(65)); await tick();
    expect(socket.sent.find(command => command.method === 'pane_input')?.params)
      .toEqual({ pane_id: P, run_id: R, data_base64: 'QQ' });
  });
});

describe('current browser connection and input ownership',()=>{
  it('keeps an incomplete remote exit report from confirming stop', async () => {
    const f = fixture(true);
    await f.selected();
    const complete = { code: 0, signal: null, leader_reaped: true, io_drained: true, timed_out: false, group_signal_error: false };
    for (const field of ['leader_reaped', 'io_drained', 'timed_out', 'group_signal_error'] as const) {
      f.setHttp(() => Response.json({ stopped: true, exit: { ...complete, [field]: !complete[field] } }));
      await expect(f.c.stopPane(P)).rejects.toMatchObject({ code: 'outcome_unknown' });
    }
    f.setHttp(path => path.endsWith('/stop') ? Response.json({ stopped: true, exit: complete }) :
      Response.json({ pane_id: P, run_id: R, status: 'exited', pid: null, exit: complete, terminal: null, error: null }));
    await expect(f.c.stopPane(P)).resolves.toBeUndefined();
  });
  it('waits for renderer completion before ACK and uses the socket grant for raw bytes',async()=>{
    const f=fixture();await f.ready();let paint!:()=>void;
    f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
    const selecting=f.c.view([P],P);await tick();const socket=f.sockets[0]!;
    expect(socket.sent.some(v=>v.method==='pane_ack')).toBe(false);
    paint();await selecting;await tick();expect(socket.sent.filter(v=>v.method==='pane_ack')).toHaveLength(1);
    f.c.input(P,Uint8Array.from([0xff,0x00,0xc3]));await tick();
    const request=socket.sent.find(v=>v.method==='pane_input')!;
    expect(request.params).toEqual({pane_id:P,run_id:R,data_base64:'_wDD'});
  });
  it('does not replay accepted or queued input after disconnect and rejects old render ACK',async()=>{
    const f=fixture();await f.selected();f.setInputReply(false);
    const old=f.sockets[0]!;f.c.input(P,Uint8Array.from([1]));f.c.input(P,Uint8Array.from([2]));await tick();
    expect(old.sent.filter(v=>v.method==='pane_input')).toHaveLength(1);
    old.drop();await tick();expect(f.notices).toContain('input_discarded');
    const next=f.sockets[1]!;next.frame({event:'welcome',connection_id:R});await tick();
    expect(next.sent.filter(v=>v.method==='pane_input')).toHaveLength(0);expect(f.c.phase).toBe('ready');
    expect(old.closed).toBe(true);
  });
  it('invalidates a pending paint callback when the connection changes',async()=>{
    const f=fixture();await f.ready();let paint!:()=>void;
    f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
    const selecting=f.c.view([P],P).catch(()=>{});await tick();const old=f.sockets[0]!;old.drop();await tick();
    paint();await selecting;await tick();expect(old.sent.some(v=>v.method==='pane_ack')).toBe(false);
  });
  it('drains already sent old-pane frames until unsubscribe completes',async()=>{
    const f=fixture();await f.selected();const s=f.sockets[0]!,original=s.handler;
    s.handler=value=>{
      if(value.method==='pane_unsubscribe') { const h=header('2','1');s.frame(h);s.frame(rows([],'2'));s.frame(commit('2')); }
      original(value);
    };
    await f.c.view([],null);await tick();expect(f.c.phase).toBe('ready');expect(f.c.status).toBeNull();
    expect(s.sent.filter(v=>v.method==='pane_ack')).toHaveLength(1);
  });
  it('rejects an oversized paste atomically and preserves queued caller bytes',async()=>{
    const f=fixture();await f.selected();const s=f.sockets[0]!;f.setInputReply(false);
    expect(()=>f.c.input(P,new Uint8Array(65537))).toThrow(new OperationError('input_limit'));
    expect(s.sent.some(v=>v.method==='pane_input')).toBe(false);
    const bytes=new Uint8Array([1,2]);f.c.input(P,bytes);bytes.fill(9);await tick();
    expect(s.sent.find(v=>v.method==='pane_input')!.params!.data_base64).toBe('AQI');
    f.c.input(P,new Uint8Array(65534));expect(()=>f.c.input(P,new Uint8Array(1))).toThrow(new OperationError('input_limit'));
  });
  it('splits paste into native 8KiB chunks exactly, without converting binary to text',async()=>{
    const f=fixture();await f.selected();const bytes=new Uint8Array(16385).fill(255);f.c.input(P,bytes);await tick();await tick();
    const inputs=f.sockets[0]!.sent.filter(v=>v.method==='pane_input');
    expect(inputs.map(v=>Buffer.from(String(v.params!.data_base64),'base64url').length)).toEqual([8192,8192,1]);
  });
  it('shows outcome_unknown once and discards subsequent keys without replay',async()=>{
    const f=fixture();await f.selected();f.setInputReply(false);const s=f.sockets[0]!;
    f.c.input(P,new Uint8Array([1]));f.c.input(P,new Uint8Array([2]));await tick();
    s.frame({id:s.sent.find(v=>v.method==='pane_input')!.id,error:{code:'outcome_unknown'}});await tick();
    expect(f.notices).toContain('outcome_unknown');expect(s.sent.filter(v=>v.method==='pane_input')).toHaveLength(1);
  });
  it('expires a request as unknown and renews its connection rather than reusing its ticket',async()=>{
    vi.useFakeTimers();const f=fixture();await f.selected();f.setInputReply(false);
    f.c.input(P,new Uint8Array([1]));await tick();await vi.advanceTimersByTimeAsync(5001);await tick();
    expect(f.sockets[0]!.closed).toBe(true);expect(f.sockets).toHaveLength(2);
    expect(f.sockets[1]!.sent.filter(v=>v.method==='pane_input')).toHaveLength(0);
  });
  it('ignores a timed-out notification reply from a replaced workspace without closing the current terminal', async () => {
    vi.useFakeTimers();
    const f = fixture();
    await f.selected();
    const socket = f.sockets[0]!;
    socket.handler = () => {};
    let current = true;
    const old = f.c.subscribeLive(W, P, () => current).catch(error => error);
    await tick();
    const first = socket.sent.at(-1)!;
    current = false;
    const live = f.c.subscribeLive(P, R, () => true);
    await tick();
    const second = socket.sent.at(-1)!;
    socket.reply(second.id, {workspace_id: P, watch_id: R, revision: '1', notices: []});
    await expect(live).resolves.toMatchObject({watch_id: R});
    await vi.advanceTimersByTimeAsync(5001);
    expect(await old).toMatchObject({code: 'stale_connection'});
    socket.reply(first.id, {workspace_id: W, watch_id: P, revision: '1', notices: []});
    await tick();
    expect(socket.closed).toBe(false);
    expect(f.sockets).toHaveLength(1);
    expect(f.c.phase).toBe('ready');
  });
  it('requires reauthentication after session revocation',async()=>{
    const f=fixture();await f.selected();f.setHttp(()=>new Response('',{status:401}));f.sockets[0]!.drop();await tick();
    expect(f.c.phase).toBe('auth_required');expect(f.c.state).toBeNull();expect(f.sockets).toHaveLength(1);
  });
  it('stops automatic reconnect after six unsuccessful attempts',async()=>{
    const f=fixture();f.setHttp(()=>new Response('',{status:503}));await f.c.start();await tick();await tick();
    expect(f.c.phase).toBe('offline');expect(f.fetches).toHaveLength(7);
  });
  it('fails closed for malformed native frames and duplicate welcome, with no auto retry',async()=>{
    const f=fixture();await f.selected();f.sockets[0]!.frame({...header('2','1'),cols:'2'});await tick();
    expect(f.c.phase).toBe('protocol_error');expect(f.sockets).toHaveLength(1);
    expect(()=>f.c.input(P,new Uint8Array([1]))).toThrow(OperationError);
  });
  it('rejects an unknown reply ticket instead of applying it to another operation',async()=>{
    const f=fixture();await f.ready();f.sockets[0]!.reply(999,{accepted_bytes:1});await tick();expect(f.c.phase).toBe('protocol_error');
  });
  it('fences resize and stop with the current connection and run, without token headers',async()=>{
    const f=fixture();await f.selected();f.setHttp(path=>Response.json(path.endsWith('/resize')?{resized:true,deferred:false}:{authenticated:true}));
    await f.c.resize(P,R,80,24,800,480);const request=f.fetches.at(-1)!;
    expect(request.path).toBe(`/api/v1/panes/${P}/resize`);
    expect(request.init!.headers).toEqual({'Soda-Connection-Id':C,'Soda-Run-Id':R,'Content-Type':'application/json'});
    expect(JSON.parse(request.init!.body as string)).toEqual({cols:80,rows:24,pixel_width:800,pixel_height:480});
  });
  it('distinguishes failed logout from successful server revocation',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>new Response('',{status:503}));
    await expect(f.c.logout()).rejects.toEqual(new OperationError('outcome_unknown'));expect(f.c.phase).toBe('ready');
    f.setHttp(()=>Response.json({authenticated:false}));await f.c.logout();expect(f.c.phase).toBe('auth_required');
  });
  it('creates through the current API and validates returned IDs',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>Response.json({workspace_id:W,tab_id:C,pane_id:P}));
    await expect(f.c.create('/tmp','/bin/sh')).resolves.toEqual({workspace_id:W,tab_id:C,pane_id:P});
    expect(f.fetches.at(-1)!.init!.body).toBe(JSON.stringify({cwd:'/tmp',shell:'/bin/sh'}));
    f.setHttp(()=>Response.json({workspace_id:W,tab_id:C,pane_id:'p-1'}));await expect(f.c.create('/tmp','/bin/sh')).rejects.toThrow('invalid current protocol');
  });
});

it('coalesces rapid unsent keystrokes behind a delayed reply without loss or replay',async()=>{
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const first=new Uint8Array([0]);f.c.input(P,first);await tick();
  const text=new TextEncoder().encode('0123456789'.repeat(20));
  for(const byte of text)expect(()=>f.c.input(P,new Uint8Array([byte]))).not.toThrow();
  const pending=socket.sent.find(v=>v.method==='pane_input')!;f.setInputReply(true);socket.reply(pending.id,{accepted_bytes:1});await tick();await tick();
  const sent=socket.sent.filter(v=>v.method==='pane_input').map(v=>Buffer.from(String(v.params!.data_base64),'base64url'));
  expect(sent).toHaveLength(2);expect(Buffer.concat(sent)).toEqual(Buffer.concat([Buffer.from(first),Buffer.from(text)]));
});

const savedImage = '/private/soda state/clipboard-images/soda-image-44444444-4444-4444-8444-444444444444.png';
const image = new Blob(['png bytes'], {type:'image/png'});
const sentInput = (socket:FakeSocket) => socket.sent.filter(frame => frame.method === 'pane_input');
const delivered = (socket:FakeSocket) => sentInput(socket).map(frame =>
  Buffer.from(String(frame.params!.data_base64),'base64url').toString());

it('reserves a menu text paste before an asynchronous clipboard read so Enter cannot overtake it', async () => {
  const f=fixture(); await f.selected();
  let finish!: (value:string)=>void;
  vi.stubGlobal('navigator',{clipboard:{readText:()=>new Promise<string>(resolve=>{finish=resolve;})}});
  const textarea = new EventTarget(), document = {activeElement:textarea}; vi.stubGlobal('document',document);
  const mode = {...header().input,bracketed_paste:true,report_all_keys_as_escape:true,report_associated_text:true};
  const snapshot = {header:{...header(),input:mode},rows:new Map(),exit:null,error:null,reset:true};
  const entry = {term:{textarea,paste:(value:string)=>f.c.input(P,new TextEncoder().encode(pasteInput(value,mode)))}};
  const registry = {get:()=>entry,isVisible:()=>true,focus:()=>{},withPaste:(_pane:string,fn:()=>void)=>fn()} as unknown as TerminalRegistry;
  const gate = {blocksTransfer:()=>false} as unknown as InputGate;
  try {
    const imageInput = new NativeImageInput(f.c,()=>registry,gate,()=>snapshot,()=>true);
    imageInput.pasteClipboard(P);
    f.c.input(P,new TextEncoder().encode('\r')); await tick();
    expect(delivered(f.sockets[0]!)).toEqual([]);
    finish('hello'); await tick(); await tick();
    expect(delivered(f.sockets[0]!)).toEqual(['\x1b[200~hello\x1b[201~','\r']);
  } finally { vi.unstubAllGlobals(); }
});

it('sends a reserved long text paste in bounded chunks before later input', async () => {
  const f=fixture(); await f.selected();
  f.c.inputClipboardImage(P,{read:async()=>({kind:'text',text:'a'.repeat(9000)}),modes:()=>({...header().input,bracketed_paste:true})});
  f.c.input(P,new TextEncoder().encode('\r')); await tick(); await tick();
  const chunks=delivered(f.sockets[0]!);
  expect(chunks.map(value=>new TextEncoder().encode(value).length)).toEqual([8192,820,1]);
  expect(chunks.join('')).toBe('\x1b[200~'+'a'.repeat(9000)+'\x1b[201~\r');
});

it('keeps a menu paste reserved while clipboard permission takes more than two seconds', async () => {
  const f=fixture(); await f.selected();
  let finish!: (value:string)=>void;
  vi.stubGlobal('navigator',{clipboard:{readText:()=>new Promise<string>(resolve=>{finish=resolve;})}});
  const textarea = new EventTarget(), document = {activeElement:textarea}; vi.stubGlobal('document',document);
  const mode = {...header().input,bracketed_paste:true};
  const snapshot = {header:{...header(),input:mode},rows:new Map(),exit:null,error:null,reset:true};
  const entry = {term:{textarea,paste:(value:string)=>f.c.input(P,new TextEncoder().encode(pasteInput(value,mode)))}};
  const registry = {get:()=>entry,isVisible:()=>true,focus:()=>{},withPaste:(_pane:string,fn:()=>void)=>fn()} as unknown as TerminalRegistry;
  const gate = {blocksTransfer:()=>false} as unknown as InputGate;
  try {
    const imageInput = new NativeImageInput(f.c,()=>registry,gate,()=>snapshot,()=>true);
    imageInput.pasteClipboard(P);
    f.c.input(P,new TextEncoder().encode('\r'));
    await new Promise(resolve=>setTimeout(resolve,2150)); await tick();
    expect(delivered(f.sockets[0]!)).toEqual([]);
    finish('allowed'); await tick(); await tick();
    expect(delivered(f.sockets[0]!)).toEqual(['\x1b[200~allowed\x1b[201~','\r']);
  } finally { vi.unstubAllGlobals(); }
}, 10000);

it('reads with the gesture and orders the saved path between earlier and later keys', async () => {
  const f=fixture();
  await f.selected();
  const socket=f.sockets[0]!;
  f.setInputReply(false);
  f.c.input(P,new TextEncoder().encode('earlier'));
  const first=sentInput(socket)[0]!;
  let finishUpload!:(response:Response)=>void;
  f.setHttp(()=>new Promise(resolve=>{finishUpload=resolve;}));
  const read=vi.fn(async()=>image);
  const finished=vi.fn(()=>{throw new Error('cleanup failure');});
  let bracketed=false;
  f.c.inputClipboardImage(P,{read,onFinished:finished,modes:()=>({...header().input,bracketed_paste:bracketed})});
  f.c.input(P,new TextEncoder().encode('later'));
  expect(read).toHaveBeenCalledOnce();
  expect(f.fetches.some(request=>request.path.endsWith('/clipboard-image'))).toBe(false);
  expect(delivered(socket)).toEqual(['earlier']);
  f.setInputReply(true);
  socket.reply(first.id,{accepted_bytes:7});
  await tick();
  const {path,init}=f.fetches.at(-1)!;
  expect(path).toBe(`/api/v1/panes/${P}/clipboard-image`);
  expect(init?.body).toBe(image);
  expect(init?.headers).toEqual({'Content-Type':'image/png','Soda-Connection-Id':C,'Soda-Run-Id':R});
  expect(delivered(socket)).toEqual(['earlier']);
  bracketed=true;
  finishUpload(Response.json({path:savedImage},{status:201}));
  await tick();
  expect(delivered(socket)).toEqual(['earlier',`\x1b[200~${savedImage}\x1b[201~`,'later']);
  expect(finished).toHaveBeenCalledOnce();
});

it('ignores late image replies after switching away and back, preserving the new input', async () => {
  const f=fixture();
  await f.selected();
  let finishUpload!:(response:Response)=>void;
  f.setHttp(path=>path.endsWith('/clipboard-image')?new Promise(resolve=>{finishUpload=resolve;})
    :Response.json({pane_id:P,run_id:R,status:'running',pid:1,exit:null,terminal:null,error:null}));
  f.c.inputClipboardImage(P,{read:async()=>image,modes:()=>header().input});
  await tick();
  const upload=f.fetches.at(-1)!.init;
  f.c.input(P,new TextEncoder().encode('old'));
  await f.c.view([],null);
  await f.c.view([P],P);
  f.c.input(P,new TextEncoder().encode('current'));
  finishUpload(Response.json({path:savedImage},{status:201}));
  await tick();
  expect(upload?.signal?.aborted).toBe(true);
  expect(delivered(f.sockets[0]!)).toEqual(['current']);
  expect(f.fetches.filter(request=>request.path.endsWith('/clipboard-image'))).toHaveLength(1);
});

it('uses the selected SSH WebSocket for bounded image chunks before later keys', async () => {
  const f = fixture(true);
  await f.selected();
  const socket = f.sockets[0]!, original = socket.handler;
  const bytes = new Uint8Array(clipboardChunkBytes + 2).fill(97);
  const transfer = C;
  let finish!: Sent;
  const parts: Buffer[] = [];
  socket.handler = command => {
    if (command.method === 'clipboard_image_begin') {
      expect(command.params).toEqual({workspace_id: W, pane_id: P, run_id: R, mime: 'image/png', size: bytes.length});
      queueMicrotask(() => socket.reply(command.id, {transfer_id: transfer}));
    } else if (command.method === 'clipboard_image_chunk') {
      const offset = parts.reduce((length, part) => length + part.length, 0);
      expect(command.params).toMatchObject({transfer_id: transfer, offset});
      const part = Buffer.from(String(command.params?.data), 'base64');
      parts.push(part);
      queueMicrotask(() => socket.reply(command.id, {next_offset: offset + part.length}));
    } else if (command.method === 'clipboard_image_commit') {
      finish = command;
    } else original(command);
  };
  f.c.input(P, new TextEncoder().encode('before'));
  f.c.inputClipboardImage(P, {read: async () => new Blob([bytes], {type:'image/png'}), modes: () => header().input});
  f.c.input(P, new TextEncoder().encode('after'));
  await vi.waitFor(() => expect(finish).toBeDefined());
  expect(parts.map(part => part.length)).toEqual([clipboardChunkBytes, 2]);
  expect(Buffer.concat(parts)).toEqual(Buffer.from(bytes));
  expect(delivered(socket)).toEqual(['before']);
  expect(f.fetches.some(request => request.path.endsWith('/clipboard-image'))).toBe(false);
  expect(finish.params).toEqual({transfer_id: transfer});
  socket.reply(finish.id, {path: savedImage});
  await tick();
  expect(delivered(socket)).toEqual(['before', savedImage, 'after']);
});

it('cancels a late begin on the retained SSH socket after retiring its input scope', async () => {
  const f = fixture(true);
  await f.selected();
  const socket = f.sockets[0]!, original = socket.handler;
  const scope = new AbortController();
  let begin!: Sent;
  socket.handler = command => {
    if (command.method === 'clipboard_image_begin') begin = command;
    else if (command.method === 'clipboard_image_cancel') socket.reply(command.id, {cancelled: true});
    else original(command);
  };
  f.c.inputClipboardImage(P, {read: async () => image, scope: scope.signal, modes: () => header().input});
  f.c.input(P, new TextEncoder().encode('retired'));
  await tick();
  expect(begin).toBeDefined();
  scope.abort();
  await tick();
  socket.reply(begin.id, {transfer_id: C});
  await tick();
  expect(socket.sent.filter(command => command.method.startsWith('clipboard_image_')).map(command => command.method))
    .toEqual(['clipboard_image_begin', 'clipboard_image_cancel']);
  expect(socket.sent.at(-1)?.params).toEqual({transfer_id: C});
  expect(delivered(socket)).toEqual([]);
  f.c.input(P, new TextEncoder().encode('current'));
  await tick();
  expect(delivered(socket)).toEqual(['current']);
});

it('restores the terminal key and its event order when clipboard permission fails', async () => {
  const f=fixture();
  await f.selected();
  let deny!:(reason:Error)=>void;
  let fallback=false;
  f.c.inputClipboardImage(P,{
    read:()=>new Promise((_,reject)=>{deny=reject;}), fallback:'\x16',
    onFallback:()=>{fallback=true;}, modes:()=>header().input,
  });
  f.c.input(P,new TextEncoder().encode('before release'));
  f.c.input(P,new TextEncoder().encode('release'),()=>fallback);
  f.c.input(P,new TextEncoder().encode('after release'));
  expect(delivered(f.sockets[0]!)).toEqual([]);
  deny(new Error('denied'));
  await tick();
  expect(delivered(f.sockets[0]!)).toEqual(['\x16','before release','release','after release']);
  expect(f.fetches.some(request=>request.path.endsWith('/clipboard-image'))).toBe(false);
});

it('does not send a fallback key or an unsafe path after a transfer failure', async () => {
  const f=fixture();
  await f.selected();
  f.setHttp(()=>Response.json({path:'/tmp/elsewhere.png'},{status:201}));
  f.c.inputClipboardImage(P,{read:async()=>image,fallback:'\x16',modes:()=>header().input});
  await tick();
  expect(f.notices).toContain('clipboard_image_failed');
  expect(delivered(f.sockets[0]!)).toEqual([]);
});
it('rejects malformed subscription acknowledgements',async()=>{
  const f=fixture();await f.ready();const s=f.sockets[0]!, original=s.handler;
  s.handler=value=>value.method==='pane_subscribe'?queueMicrotask(()=>s.reply(value.id,{subscribed:false})):original(value);
  await expect(f.c.view([P],P)).rejects.toThrow('invalid current protocol');expect(f.c.phase).toBe('protocol_error');
});
it('does not report success for a malformed logout response',async()=>{
  const f=fixture();await f.ready();f.setHttp(()=>Response.json({authenticated:true}));
  await expect(f.c.logout()).rejects.toThrow('invalid current protocol');expect(f.c.phase).toBe('ready');
});

it('keeps the active input budget through a same-connection selection change',async()=>{
  const f=fixture();await f.selected();f.setInputReply(false);const s=f.sockets[0]!;
  f.c.input(P,new Uint8Array(8192));await tick();
  const pending=s.sent.find(v=>v.method==='pane_input')!;
  await f.c.view([],null);await f.c.view([P],P);
  s.reply(pending.id,{accepted_bytes:8192});await tick();
  expect(()=>f.c.input(P,new Uint8Array(73728))).toThrow(new OperationError('input_limit'));
  expect(()=>f.c.input(P,new Uint8Array(65536))).not.toThrow();
});
it('bounds reconnect attempts when every selected subscription closes before its first snapshot',async()=>{
 const f=fixture();await f.selected();f.sockets[0]!.drop();let last=f.sockets[0]!;
 for(let i=0;i<7;i++){
  await tick();const socket=f.sockets.at(-1)!;if(socket===last)break;last=socket;const handler=socket.handler;
  socket.handler=value=>{if(value.method==='pane_subscribe')queueMicrotask(()=>socket.drop());else handler(value);};
  socket.frame({event:'welcome',connection_id:C});await tick();await tick();
 }
 expect(f.c.phase).toBe('offline');expect(f.sockets).toHaveLength(7);
});

it('sends one current topology intent and validates its result without changing selection',async()=>{
 const f=fixture();await f.selected();f.setHttp(()=>Response.json({tab_id:C,pane_id:R}));
 const edit={op:'add_tab' as const,workspace_id:W,cwd:'/tmp',shell:'/bin/sh'};
 await expect(f.c.edit(edit)).resolves.toEqual({tab_id:C,pane_id:R});
 const calls=f.fetches.filter(v=>v.path==='/api/v1/workspace-operations');expect(calls).toHaveLength(1);
 expect(calls[0]!.init).toMatchObject({method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json'},body:JSON.stringify(edit)});
 expect(f.c.status?.pane_id).toBe(P);
 f.setHttp(()=>Response.json({tab_id:C,pane_id:'p-1'}));await expect(f.c.edit(edit)).rejects.toThrow('invalid current protocol');
});
it('does not apply a delayed topology reply to a renewed connection or replay it',async()=>{
 const f=fixture();await f.ready();let release!:(response:Response)=>void;
 f.setHttp(()=>new Promise<Response>(resolve=>{release=resolve;}));
 const operation=f.c.edit({op:'close_pane',pane_id:P});f.c.dispose();
 release(Response.json({closed:true}));await expect(operation).rejects.toEqual(new OperationError('outcome_unknown'));
 expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);expect(f.c.phase).toBe('offline');
});
it('rejects oversized topology input before HTTP and reports explicit validation errors',async()=>{
 const f=fixture();await f.ready();const before=f.fetches.length;
 await expect(f.c.edit({op:'rename_pane',pane_id:P,label:'あ'.repeat(8192)})).rejects.toEqual(new OperationError('invalid_input'));
 expect(f.fetches).toHaveLength(before);
 f.setHttp(()=>new Response('',{status:400}));await expect(f.c.edit({op:'close_pane',pane_id:P})).rejects.toEqual(new OperationError('invalid_input'));
 expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);
});

it('sends the confirmed close set once and refreshes state after a conflict without replaying deletion',async()=>{
 const f=fixture();await f.selected();f.setHttp(()=>new Response('',{status:409}));
 await expect(f.c.edit({op:'close_tab',tab_id:domain().snapshot.workspaces[0]!.tabs[0]!.id,expected_pane_ids:[P]})).rejects.toEqual(new OperationError('conflict'));
 const operation=f.fetches.filter(v=>v.path==='/api/v1/workspace-operations');expect(operation).toHaveLength(1);expect(JSON.parse(operation[0]!.init!.body as string).expected_pane_ids).toEqual([P]);
 const socket=f.sockets[0]!,handler=socket.handler,fresh=domain();fresh.snapshot.workspaces[0]!.label='refreshed';
 socket.handler=value=>{if(value.method==='state_read')queueMicrotask(()=>socket.reply(value.id,fresh));else handler(value);};
 await f.c.refreshState();expect(f.c.state?.snapshot.workspaces[0]!.label).toBe('refreshed');expect(f.c.status?.pane_id).toBe(P);expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);
});
it('does not roll back a newer notification when a state-read continuation runs later',async()=>{
 const f=fixture();await f.ready();const socket=f.sockets[0]!,handler=socket.handler,read=domain(),later=domain();
 read.snapshot.workspaces[0]!.label='read';later.snapshot.workspaces[0]!.label='later';
 socket.handler=value=>{if(value.method==='state_read')queueMicrotask(()=>{socket.reply(value.id,read);socket.frame({event:'state_changed',state:later});});else handler(value);};
 await f.c.refreshState();await tick();expect(f.c.state?.snapshot.workspaces[0]!.label).toBe('later');
});

const Q='66666666-6666-4666-8666-666666666666';
function multi(f:ReturnType<typeof fixture>){
 f.setHttp(path=>Response.json(path.endsWith('/status')?{pane_id:path.split('/')[4],run_id:R,status:'running',pid:1,exit:null,terminal:null,error:null}:{authenticated:true}));
 const socket=f.sockets.at(-1)!,original=socket.handler;
 socket.handler=value=>{
  if(value.method!=='pane_subscribe'){original(value);return;}
  queueMicrotask(()=>{
   socket.reply(value.id,{subscribed:true});
   const pane_id=String(value.params!.pane_id);
   socket.frame({...header(),pane_id});socket.frame({...rows(),pane_id});socket.frame({...commit(),pane_id});
  });
 };
 return socket;
}
it('multiplexes 64 pane models without filling the control queue and frees hidden subscriptions',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);
 const panes=Array.from({length:64},(_,i)=>`77777777-7777-4777-8777-${String(i+1).padStart(12,'0')}`);
 await f.c.view(panes,panes[0]!);await tick();
 expect(socket.sent.filter(v=>v.method==='pane_subscribe')).toHaveLength(64);
 expect(socket.sent.filter(v=>v.method==='pane_ack')).toHaveLength(64);expect(f.c.statuses.size).toBe(64);expect(f.rendered).toHaveLength(64);
 await expect(f.c.view([...panes,Q],Q)).rejects.toEqual(new OperationError('observation_limit'));
 const before=socket.sent.length;await f.c.view(panes,panes[63]!);
 expect(socket.sent.slice(before).some(v=>v.method==='pane_subscribe'||v.method==='pane_unsubscribe')).toBe(false);
 f.c.input(panes[63]!,new Uint8Array([1]));await tick();expect(socket.sent.filter(v=>v.method==='pane_input').at(-1)!.params!.pane_id).toBe(panes[63]);
 expect(()=>f.c.input(panes[0]!,new Uint8Array([1]))).toThrow(OperationError);
 await f.c.view([],null);expect(f.c.statuses.size).toBe(0);expect(socket.sent.filter(v=>v.method==='pane_unsubscribe')).toHaveLength(64);
});
it('keeps background sequences and ACKs separate from the active input owner',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);await f.c.view([P,Q],P);
 socket.frame({...header('2','1'),pane_id:Q});socket.frame({...rows([],'2'),pane_id:Q});socket.frame({...commit('2'),pane_id:Q});await tick();
 expect(f.c.status?.pane_id).toBe(P);f.c.input(P,new Uint8Array([65]));await tick();
 expect(socket.sent.filter(v=>v.method==='pane_ack').at(-1)!.params).toMatchObject({pane_id:Q,run_id:R,sequence:'2'});
 expect(socket.sent.filter(v=>v.method==='pane_input').at(-1)!.params!.pane_id).toBe(P);
 await f.c.view([P],P);const count=socket.sent.filter(v=>v.method==='pane_subscribe').length;
 await f.c.view([P,Q],Q);expect(socket.sent.filter(v=>v.method==='pane_subscribe')).toHaveLength(count+1);expect(f.c.phase).toBe('ready');
});
it('rejects input until the actual pane paint completes even after subscribe reply',async()=>{
 const f=fixture();await f.ready();multi(f);let paint!:()=>void;
 f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
 const view=f.c.view([P],P);await tick();expect(()=>f.c.input(P,new Uint8Array([1]))).toThrow(OperationError);
 paint();await view;f.c.input(P,new Uint8Array([1]));await tick();expect(f.sockets[0]!.sent.filter(v=>v.method==='pane_input')).toHaveLength(1);
});
it('discards old queued keys on an active-only switch without renewing subscriptions',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);await f.c.view([P,Q],P);f.setInputReply(false);
 f.c.input(P,new Uint8Array([1]));await tick();f.c.input(P,new Uint8Array([2]));
 await f.c.view([P,Q],Q);f.c.input(Q,new Uint8Array([3]));
 const first=socket.sent.find(v=>v.method==='pane_input')!;f.setInputReply(true);socket.reply(first.id,{accepted_bytes:1});await tick();await tick();
 expect(socket.sent.filter(v=>v.method==='pane_input').map(v=>[v.params!.pane_id,v.params!.data_base64])).toEqual([[P,'AQ'],[Q,'Aw']]);
 expect(f.notices).toContain('input_discarded');expect(socket.sent.filter(v=>v.method==='pane_subscribe')).toHaveLength(2);
});
it('drops a late status for a pane removed while the HTTP request was pending',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);let release!:(value:Response)=>void;
 f.setHttp(()=>new Promise<Response>(resolve=>{release=resolve;}));
 const first=f.c.view([P],P);await tick();const empty=f.c.view([],null);
 release(Response.json({pane_id:P,run_id:R,status:'running',pid:1,exit:null,terminal:null,error:null}));
 await Promise.all([first,empty]);expect(f.c.statuses.size).toBe(0);expect(socket.sent.some(v=>v.method==='pane_subscribe')).toBe(false);
});
it('fails closed when a visible renderer disappears instead of ACKing a nonexistent widget',async()=>{
 const f=fixture();await f.ready();multi(f);f.hooks.render=async()=>false;
 await f.c.view([P],P).catch(()=>{});await tick();expect(f.c.phase).toBe('protocol_error');expect(f.sockets[0]!.sent.some(v=>v.method==='pane_ack')).toBe(false);
});
it('enforces the aggregate model budget and inhibits input before acknowledging more data',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);
 const budget=vi.spyOn(TerminalModel.prototype,'retainedBytes','get').mockReturnValue(65*1024*1024);
 try{await f.c.view([P],P).catch(()=>{});await tick();expect(f.c.phase).toBe('protocol_error');expect(f.notices.at(-1)).toBe('observation_limit');expect(()=>f.c.input(P,new Uint8Array([1]))).toThrow(OperationError);expect(socket.sent.some(v=>v.method==='pane_ack')).toBe(false);}finally{budget.mockRestore();}
});
it('bounds ordinary fallback after an embedded primary is released during promotion',async()=>{
 vi.useFakeTimers();const f=fixture();await f.ready();let delay=false;
 const mount=await f.c.observeEmbeddedTerminal(P,R,()=>true,async (_s,current)=>delay?new Promise<boolean>(()=>{}):current());
 delay=true;const socket=f.sockets[0]!;socket.frame(header('2','1'));socket.frame(rows([],'2'));socket.frame(commit('2'));await tick();
 const guards:(()=>boolean)[]=[];f.hooks.render=(_s,current)=>{guards.push(current);return new Promise<boolean>(()=>{});};
 const viewing=f.c.view([P],P).catch(()=>{});await tick();mount.release();await tick();
 await vi.advanceTimersByTimeAsync(2501);await viewing;await tick();
 expect(guards.length).toBeGreaterThan(0);expect(guards.every(current=>!current())).toBe(true);
 expect(socket.sent.filter(row=>row.method==='pane_ack'&&row.params?.sequence==='2')).toHaveLength(0);
});
it('times out a stalled visible paint without an ACK or accepting input',async()=>{
 vi.useFakeTimers();const f=fixture();await f.ready();const socket=multi(f);
 f.hooks.render=()=>new Promise<boolean>(()=>{});
 const viewing=f.c.view([P],P);await tick();await vi.advanceTimersByTimeAsync(2501);await viewing.catch(()=>{});await tick();
 expect(f.c.phase).toBe('protocol_error');expect(socket.sent.some(v=>v.method==='pane_ack')).toBe(false);expect(()=>f.c.input(P,new Uint8Array([1]))).toThrow(OperationError);
});
it('bounds queued frames while one renderer is delayed and invalidates its late callback',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);let paint!:()=>void;
 f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
 const viewing=f.c.view([P],P);await tick();
 for(let i=0;i<129;i++)socket.frame({event:'state_changed',state:domain()});
 expect(f.c.phase).toBe('protocol_error');paint();await viewing.catch(()=>{});await tick();expect(socket.sent.some(v=>v.method==='pane_ack')).toBe(false);
});
it('cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions',async()=>{
 vi.useFakeTimers();const f=fixture();await f.ready();const socket=multi(f);
 const panes=Array.from({length:64},(_,i)=>`77777777-7777-4777-8777-${String(i+1).padStart(12,'0')}`);
 await f.c.view(panes,panes[0]!);await tick();
 const tail=panes[63]!;let paint!:()=>void;
 f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
 socket.frame({...header('2','1'),pane_id:tail});socket.frame({...rows([],'2'),pane_id:tail});socket.frame({...commit('2'),pane_id:tail});await tick();
 f.setSleep(ms=>new Promise(resolve=>setTimeout(resolve,ms)));
 const removing=f.c.view([],null);await tick();await vi.advanceTimersByTimeAsync(81);await tick();
 expect(socket.sent.filter(v=>v.method==='pane_unsubscribe')[0]!.params!.pane_id).toBe(tail);
 await vi.advanceTimersByTimeAsync(6000);await removing;paint();await tick();
 expect(f.c.phase).toBe('ready');expect(f.c.statuses.size).toBe(0);expect(socket.sent.filter(v=>v.method==='pane_ack'&&v.params!.sequence==='2')).toHaveLength(0);
});
it('retries a temporary status failure when the same pane is selected again',async()=>{
 const f=fixture();await f.ready();multi(f);let failed=false;
 f.setHttp(()=>{if(!failed){failed=true;return new Response('',{status:503});}return Response.json({pane_id:P,run_id:R,status:'running',pid:1,exit:null,terminal:null,error:null});});
 await expect(f.c.view([P],P)).rejects.toEqual(new OperationError('unavailable'));
 await f.c.view([P],P);await tick();expect(f.c.status?.pane_id).toBe(P);expect(()=>f.c.input(P,new Uint8Array([1]))).not.toThrow();
});
it('retires an uncertain subscription and obtains a fresh model on explicit retry',async()=>{
 const f=fixture();await f.ready();const socket=multi(f),handler=socket.handler;let failed=false;
 socket.handler=value=>{if(value.method==='pane_subscribe'&&!failed){failed=true;queueMicrotask(()=>socket.frame({id:value.id,error:{code:'capacity'}}));}else handler(value);};
 await expect(f.c.view([P],P)).rejects.toEqual(new OperationError('capacity'));
 await f.c.view([P],P);await tick();expect(f.c.phase).toBe('ready');expect(socket.sent.filter(v=>v.method==='pane_unsubscribe')).toHaveLength(1);expect(socket.sent.filter(v=>v.method==='pane_ack')).toHaveLength(1);
});
it('retires an in-flight pane while a different pending status read is cancelled',async()=>{
 const f=fixture();await f.ready();const socket=multi(f);await f.c.view([P],P);
 let release!:(value:Response)=>void,signal:AbortSignal|undefined,paint!:()=>void;
 f.setHttp((_path,init)=>{signal=init?.signal as AbortSignal;return new Promise<Response>(resolve=>{release=resolve;});});
 const adding=f.c.view([P,Q],P);await tick();
 f.hooks.render=()=>new Promise<boolean>(resolve=>{paint=()=>resolve(true);});
 socket.frame(header('2','1'));socket.frame(rows([],'2'));socket.frame(commit('2'));await tick();
 const removing=f.c.view([],null);
 try{await tick();expect(signal?.aborted).toBe(true);expect(socket.sent.filter(v=>v.method==='pane_unsubscribe').map(v=>v.params!.pane_id)).toEqual([P]);expect(f.c.statuses.size).toBe(0);expect(f.c.phase).toBe('ready');}
 finally{release(Response.json({pane_id:Q,run_id:R,status:'running',pid:1,exit:null,terminal:null,error:null}));paint();await Promise.allSettled([adding,removing]);}
});

describe('extension HTTP observations and accepted intents',()=>{
  it('uses the actual captured connection and caller-known UUID without retry',async()=>{
    const f=fixture();await f.ready();let sent:RequestInit|undefined;
    f.setHttp((_path,init)=>{sent=init;return Response.json(extensionRecord());});
    const result=await f.c.changeExtension(P,extensionCandidate(),{kind:'enabled',enabled:false});
    expect(result.operation_id).toBe(P);expect(sent!.headers).toMatchObject({'Soda-Connection-Id':C});
    expect(JSON.parse(String(sent!.body))).toEqual({operation_id:P,key:'user:sample',digest:'a'.repeat(64),change:{kind:'enabled',enabled:false}});
    expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(1);
  });
  it('does not send a stale extension intent, while a sent one retains its own receipt',async()=>{
    const f=fixture();await f.ready();let release!:(response:Response)=>void;
    const sent=vi.fn();let current=true;
    f.setHttp(()=>new Promise<Response>(resolve=>{release=resolve;}));
    await expect(f.c.changeExtension(P,extensionCandidate(),{kind:'enabled',enabled:false},()=>false,sent)).rejects.toMatchObject({code:'stale_connection'});
    expect(sent).not.toHaveBeenCalled();expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(0);
    const accepted=f.c.changeExtension(P,extensionCandidate(),{kind:'enabled',enabled:false},()=>current,sent);
    expect(sent).toHaveBeenCalledOnce();current=false;release(Response.json(extensionRecord()));
    expect((await accepted).status).toBe('succeeded');expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(1);
  });
  it('reads maximum log over 64KiB while retaining the ordinary session response limit',async()=>{
    const f=fixture();await f.ready();
    f.setHttp(()=>Response.json({key:'user:sample',lines:Array.from({length:200},()=> 'x'.repeat(4096)),dropped:1}));
    expect((await f.c.extensionLog('user:sample')).lines).toHaveLength(200);
    f.setHttp(()=>new Response(' '.repeat(65536)+'{"authenticated":true}'));
    await f.c.start();expect(f.c.phase).toBe('protocol_error');
  });
  it('bounds actual response bytes independently for log, candidate and operation',async()=>{
    const f=fixture();await f.ready();
    for(const [maximum,read] of [[2*1024*1024,()=>f.c.extensionLog('user:sample')],[160*1024,()=>f.c.extensionCandidate('user:sample')],[16*1024,()=>f.c.extensionOperation(P)]] as const){
      let cancelled=false;
      f.setHttp(()=>new Response(new ReadableStream<Uint8Array>({start(c){c.enqueue(new Uint8Array(maximum+1).fill(32));},cancel(){cancelled=true;}})));
      await expect(read()).rejects.toThrow('protocol');expect(cancelled).toBe(true);
    }
  });
  it('cancels read-only POSTs as unavailable and never binds a mutation to dialog cancellation',async()=>{
    const f=fixture();await f.ready();let cancel!:()=>void;
    const cancelled=new Promise<void>(resolve=>{cancel=resolve;});let signal:AbortSignal|undefined;
    f.setHttp((_path,init)=>{signal=init!.signal as AbortSignal;return new Promise<Response>((_resolve,reject)=>signal!.addEventListener('abort',()=>reject(new Error('aborted'))));});
    const reading=f.c.extensionCandidate('user:sample',cancelled);const rejected=expect(reading).rejects.toEqual(new OperationError('unavailable'));
    cancel();await rejected;expect(signal!.aborted).toBe(true);
    f.setHttp(()=>Promise.reject(new Error('lost')));
    await expect(f.c.changeExtension(P,extensionCandidate(),{kind:'approve'})).rejects.toEqual(new OperationError('outcome_unknown'));
    await tick();expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(1);
  });
  it('classifies an old-epoch mutation as unknown and uses read only after reconnect',async()=>{
    const f=fixture();await f.ready();let release!:(v:Response)=>void;
    f.setHttp(path=>path.endsWith('/change')?new Promise<Response>(r=>{release=r;}):Response.json({authenticated:true}));
    const accepted=f.c.changeExtension(P,extensionCandidate(),{kind:'enabled',enabled:false});
    const rejected=expect(accepted).rejects.toEqual(new OperationError('outcome_unknown'));
    await f.c.start();f.sockets.at(-1)!.frame({event:'welcome',connection_id:R});await tick();
    release(Response.json(extensionRecord()));await rejected;
    f.setHttp(()=>Response.json(extensionRecord()));expect((await f.c.extensionOperation(P)).status).toBe('succeeded');
    expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(1);
    expect(f.fetches.filter(r=>r.path.endsWith('/operation'))).toHaveLength(1);
  });
  it('rejects a response for another target and malformed UTF8 without replaying',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>Response.json({...extensionRecord(),key:'user:other'}));
    await expect(f.c.changeExtension(P,extensionCandidate(),{kind:'enabled',enabled:false})).rejects.toThrow('protocol');
    f.setHttp(()=>Response.json({...extensionCandidate(),key:'user:other'}));
    await expect(f.c.extensionCandidate('user:sample')).rejects.toThrow('protocol');
    f.setHttp(()=>new Response(new Uint8Array([0xff])));
    await expect(f.c.extensionLog('user:sample')).rejects.toEqual(new OperationError('unavailable'));
    expect(f.fetches.filter(r=>r.path.endsWith('/change'))).toHaveLength(1);
  });
  it('validates catalog and explicit reload/restart completion without automatic retries',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>Response.json({ready:true,problem:null,sources:[{scope:'user',root:null,config_path:'/tmp/extensions.json'}],extensions:[extensionRow()],problems:[],problems_omitted:0}));
    expect((await f.c.extensions()).extensions[0]!.id).toBe('sample');
    f.setHttp(()=>Response.json({completed:true}));await f.c.reloadExtensions();await f.c.restartExtension('user:sample');
    const request=f.fetches.find(r=>r.path.endsWith('/restart'))!;expect(JSON.parse(String(request.init!.body))).toEqual({key:'user:sample'});
    f.setHttp(()=>new Response('',{status:503}));await expect(f.c.reloadExtensions()).rejects.toEqual(new OperationError('outcome_unknown'));
    expect(f.fetches.filter(r=>r.path.endsWith('/reload'))).toHaveLength(2);
  });
});

describe('current registration reads and accepted edits',()=>{
  const target={scope:'user'} as const,version='a'.repeat(64);
  const edit=()=>({kind:'replace' as const,id:'sample',raw:' {"id":"sample", "enabled":false, "enabled":true} '});
  it('uses the captured real connection, exact raw entry and one caller-known operation ID',async()=>{
    const f=fixture();await f.ready();let release!:(value:Response)=>void;
    f.setHttp(()=>new Promise<Response>(resolve=>{release=resolve;}));
    const intent=edit(),raw=intent.raw,saving=f.c.editRegistration(P,target,version,intent);intent.id='changed';intent.raw='{}';
    const sent=f.fetches.at(-1)!;expect(sent.path).toBe('/api/v1/extension-registrations/edit');
    expect(sent.init!.headers).toMatchObject({'Soda-Connection-Id':C});expect(String(sent.init!.body)).toContain('"entry":'+raw+'}}');
    release(Response.json(registrationRecordFixture()));expect((await saving).operation_id).toBe(P);
    expect(f.fetches.filter(r=>r.path.endsWith('/edit'))).toHaveLength(1);
  });
  it('reads a current source envelope above 64KiB without loosening ordinary or result limits',async()=>{
    const f=fixture();await f.ready();const source=registrationSourceFixture(),entry=source.document.extensions[0]!;
    const value={...source,path:'/tmp/'+'x'.repeat(3500),document:{schema_version:1,extensions:[
      {...entry,execution:{kind:'native',program:'/tmp/peer',args:Array(4).fill('x'.repeat(8192))}},
      {...entry,id:'second',execution:{kind:'native',program:'/tmp/peer',args:[...Array(3).fill('x'.repeat(8192)),'x'.repeat(6400)]}},
    ]}};expect(new TextEncoder().encode(JSON.stringify(value)).length).toBeGreaterThan(65536);
    f.setHttp(()=>Response.json(value));expect((await f.c.registrationSource(target)).document!.extensions).toHaveLength(2);
    for(const [limit,read] of [[128*1024,()=>f.c.registrationSource(target)],[16*1024,()=>f.c.registrationOperation(P)]] as const){
      let cancelled=false;f.setHttp(()=>new Response(new ReadableStream<Uint8Array>({start(c){c.enqueue(new Uint8Array(limit+1).fill(32));},cancel(){cancelled=true;}})));
      await expect(read()).rejects.toThrow('protocol');expect(cancelled).toBe(true);
    }
  });
  it('rejects another target, wrong operation ID or intent and never reads a control record as registration',async()=>{
    const f=fixture();await f.ready();const source=registrationSourceFixture(),r=registrationRecordFixture();
    f.setHttp(()=>Response.json({...source,target:{scope:'project',workspace_id:W},root:'/tmp'}));await expect(f.c.registrationSource(target)).rejects.toThrow('protocol');
    f.setHttp(()=>Response.json({...r,operation_id:R}));await expect(f.c.registrationOperation(P)).rejects.toThrow('protocol');
    for(const value of [extensionRecord(),{...r,digest:'b'.repeat(64)},{...r,change:{...r.change,kind:'registration_remove'}}]){
      f.setHttp(()=>Response.json(value));await expect(f.c.editRegistration(P,target,version,edit())).rejects.toThrow('protocol');
    }
    expect(f.fetches.filter(r=>r.path.endsWith('/edit'))).toHaveLength(3);
  });
  it('aborts read-only POSTs but an accepted edit stays unknown on loss without replay',async()=>{
    const f=fixture();await f.ready();let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});let signal!:AbortSignal;
    f.setHttp((_path,init)=>{signal=init!.signal as AbortSignal;return new Promise<Response>((_resolve,reject)=>signal.addEventListener('abort',()=>reject(Error('aborted'))));});
    const reading=f.c.registrationSource(target,cancelled),rejected=expect(reading).rejects.toEqual(new OperationError('unavailable'));cancel();await rejected;expect(signal.aborted).toBe(true);
    f.setHttp(()=>Promise.reject(Error('lost')));await expect(f.c.editRegistration(P,target,version,edit())).rejects.toEqual(new OperationError('outcome_unknown'));
    expect(f.fetches.filter(r=>r.path.endsWith('/edit'))).toHaveLength(1);
  });
  it('discards an old-epoch reply and can read its known ID with the renewed connection',async()=>{
    const f=fixture();await f.ready();let release!:(value:Response)=>void;
    f.setHttp(path=>path.endsWith('/edit')?new Promise<Response>(resolve=>{release=resolve;}):Response.json({authenticated:true}));
    const saving=f.c.editRegistration(P,target,version,edit()),unknown=expect(saving).rejects.toEqual(new OperationError('outcome_unknown'));
    await f.c.start();f.sockets.at(-1)!.frame({event:'welcome',connection_id:R});await tick();release(Response.json(registrationRecordFixture()));await unknown;
    f.setHttp(()=>Response.json(registrationRecordFixture()));expect((await f.c.registrationOperation(P)).status).toBe('succeeded');
    expect(f.fetches.filter(r=>r.path.endsWith('/edit'))).toHaveLength(1);expect(f.fetches.filter(r=>r.path.endsWith('/operation'))).toHaveLength(1);
  });
});

describe('display control completion cannot block terminal retirement',()=>{
 const capabilities={panel:true,band:true,actions:true,script_html:true,collapse:true};
 for(const kind of ['subscribe','ready','closed'] as const)it(`sends pane unsubscribe while a display ${kind} reply is held`,async()=>{
  const f=fixture();await f.selected();const socket=f.sockets[0]!,original=socket.handler;
  socket.handler=request=>{if(request.method==='display_subscribe'||request.method==='display_frame')return;original(request);};
  const held=(kind==='subscribe'?f.c.displaySubscribe([P],capabilities):f.c.displayFrame(W,{pane_id:P,id:C,version:R},kind)).catch(()=>{});
  await tick();expect(socket.sent.some(request=>request.method.startsWith('display_'))).toBe(true);
  const retired=f.c.view([],null).catch(()=>{});await tick();
  expect(socket.sent.filter(request=>request.method==='pane_unsubscribe')).toHaveLength(1);await retired;
  f.c.dispose();await held;
 });
 it('counts unanswered display replies toward the same finite control capacity',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets[0]!,original=socket.handler;socket.handler=request=>{if(request.method==='display_subscribe')return;original(request);};
  const sleeps:number[]=[];f.setSleep(async ms=>{sleeps.push(ms);});
  const held=Array.from({length:32},()=>f.c.displaySubscribe([P],capabilities).catch(()=>{}));
  await expect(f.c.displaySubscribe([P],capabilities)).rejects.toMatchObject({code:'busy'});
  for(let i=0;i<8;i++)await tick();
  expect(socket.sent.filter(request=>request.method==='display_subscribe')).toHaveLength(32);expect(sleeps).toEqual(Array(32).fill(80));
  f.c.dispose();await Promise.all(held);
 });
});

it('rejects known app panes before terminal status reads or subscriptions',async()=>{
 const f=fixture();await f.ready();const d=domain();
 d.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.content={kind:'app',binding:{id:R,extension_key:'opaque:app'}};
 f.sockets[0]!.frame({event:'state_changed',state:d});await tick();
 const fetched=f.fetches.length;
 await expect(f.c.view([P],P)).rejects.toMatchObject({code:'invalid_input'});
 await f.c.view([],null);await tick();
 expect(f.fetches.length).toBe(fetched);
 expect(f.sockets[0]!.sent.some(v=>v.method==='pane_subscribe')).toBe(false);
});

describe('current authenticated app API consumer',()=>{
 it('uses the current connection for catalog/configuration and session-only semantic routes',async()=>{
  const f=fixture();await f.ready();
  f.setHttp((path,init)=>{
   if(path.endsWith('/catalog'))return Response.json(appCatalogFixture());
   if(path.endsWith('/list'))return Response.json(publicOperationsFixture());
   const domain=path.includes('/plugin-operations/')?'call':'config';
   return Response.json(rawAppOperationFixture(domain,I),{status:path.endsWith('/change')||path.endsWith('/call')?202:200});
  });
  expect((await f.c.appCatalog(W)).workspace_id).toBe(W);
  await f.c.appMutate(I,{kind:'config',expected_revision:1,change:{kind:'create',workspace_id:W,label:'App',selection:appSelectionFixture()}});
  await f.c.appOperation(I,'config');
  expect((await f.c.appPublicOperations('user:app-example',I)).target.instance_id).toBe(I);
  await f.c.appMutate(I,{kind:'call',extension_key:'user:app-example',instance_id:I,operation:'echo',params_json:'{"max":18446744073709551615}'});
  await f.c.appOperation(I,'call');
  const requests=f.fetches.filter(v=>v.path.includes('/apps/')||v.path.includes('/plugin-operations/'));expect(requests).toHaveLength(6);
  for(const r of requests){expect(r.init?.method).toBe('POST');expect(r.init?.credentials).toBe('same-origin');expect(r.init?.cache).toBe('no-store');expect(new Headers(r.init?.headers).get('Soda-Connection-Id')).toBe(r.path.includes('/apps/')?C:null);}
  const call=requests.find(v=>v.path.endsWith('/call'))!;expect(String(call.init!.body)).toContain('18446744073709551615');
  expect(requests.filter(v=>v.path.endsWith('/change')||v.path.endsWith('/call'))).toHaveLength(2);
 });
 it('rejects stale catalog results after connection epoch changes and never accepts old confirmation data',async()=>{
  const f=fixture();await f.ready();let finish!:(r:Response)=>void;
  f.setHttp(()=>new Promise<Response>(resolve=>{finish=resolve;}));
  const reading=f.c.appCatalog(W);const observed=expect(reading).rejects.toEqual(new OperationError('stale_connection'));
  await tick();f.c.dispose();finish(Response.json(appCatalogFixture()));await observed;
 });
 it('retains read-only error semantics and never retries a rejected mutation',async()=>{
  const f=fixture();await f.ready();f.setHttp(()=>Response.json({private:'not returned'},{status:503}));
  await expect(f.c.appCatalog(W)).rejects.toEqual(new OperationError('unavailable'));
  await expect(f.c.appMutate(I,{kind:'config',expected_revision:1,change:{kind:'close_tab',tab_id:'44444444-4444-4444-8444-444444444444'}})).rejects.toEqual(new OperationError('outcome_unknown'));
  expect(f.fetches.filter(v=>v.path.endsWith('/change'))).toHaveLength(1);
 });
 it('strict app JSON, status and identity checks reject malformed replies and cancel bodies',async()=>{
  const f=fixture();await f.ready();const {ProtocolError}=await import('../src/protocol');
  for(const reply of [new Response(JSON.stringify(appCatalogFixture()).replace('"source_revision":1','"source_revision":1,"source_revision":2'),{headers:{'Content-Type':'application/json'}}),Response.json({...appCatalogFixture(),workspace_id:I}),new Response(JSON.stringify(appCatalogFixture()),{headers:{'Content-Type':'text/plain'}}),Response.json(appCatalogFixture(),{status:202})]){
   f.setHttp(()=>reply);await expect(f.c.appCatalog(W)).rejects.toThrow(ProtocolError);
  }
  f.setHttp(()=>Response.json({...rawAppOperationFixture('config'),operation_id:V},{status:202}));
  await expect(f.c.appMutate(I,{kind:'config',expected_revision:1,change:{kind:'close_pane',pane_id:P}})).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json(rawAppOperationFixture('call',V)));
  await expect(f.c.appOperation(I,'call')).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({...publicOperationsFixture(),target:{...publicOperationsFixture().target,instance_id:V}}));
  await expect(f.c.appPublicOperations('user:app-example',I)).rejects.toThrow(ProtocolError);
 });
 it('rejects declared and cumulative app body overflow before waiting for an unfinished response',async()=>{
  const f=fixture();await f.ready();const {ProtocolError}=await import('../src/protocol');
  for(const declared of [true,false]){
   let cancelled=false;
   f.setHttp(()=>new Response(new ReadableStream<Uint8Array>({start(c){if(!declared)c.enqueue(new Uint8Array(512*1024+1).fill(32));},cancel(){cancelled=true;}}),{headers:{'Content-Type':'application/json',...(declared?{'Content-Length':'10000000'}:{})}}));
   await expect(f.c.appCatalog(W)).rejects.toThrow(ProtocolError);expect(cancelled).toBe(true);
  }
 });
 it('cancellation aborts only the current read and a mutation from an old epoch remains outcome unknown',async()=>{
  const f=fixture();await f.ready();let abort!:()=>void,wasAborted=false;
  const cancelled=new Promise<void>(resolve=>{abort=resolve;});
  f.setHttp((_path,init)=>new Response(new ReadableStream<Uint8Array>({start(c){init!.signal!.addEventListener('abort',()=>{wasAborted=true;c.error(new DOMException('aborted','AbortError'));});}}),{headers:{'Content-Type':'application/json'}}));
  const reading=f.c.appCatalog(W,cancelled);const readResult=expect(reading).rejects.toBeInstanceOf(OperationError);await tick();abort();await readResult;expect(wasAborted).toBe(true);
  let finish!:(r:Response)=>void;f.setHttp(()=>new Promise<Response>(resolve=>{finish=resolve;}));
  const change=f.c.appMutate(I,{kind:'config',expected_revision:1,change:{kind:'close_pane',pane_id:P}}),result=expect(change).rejects.toEqual(new OperationError('outcome_unknown'));
  await tick();f.c.dispose();finish(Response.json(rawAppOperationFixture(),{status:202}));await result;
 });
});


describe('current native file transport',()=>{
 it('calls all six session endpoints without synthetic screen grants and binds returned IDs and paths',async()=>{
  const f=fixture();await f.ready();f.setHttp(path=>Response.json(path.endsWith('/scope')?fileScopeFixture():path.endsWith('/list')?{path:'',entries:[{name:'notes.txt',kind:'file'}],limited:false,skipped:0}:path.endsWith('/read')?fileReadFixture():path.endsWith('/search')?{matches:[{path:'notes.txt',line:null,snippet:null}],limited:false,skipped:0}:path.endsWith('/save')?fileStatusFixture('queued'):fileStatusFixture('saved')));
  await f.c.fileScope(W);await f.c.fileList(FS,'');await f.c.fileRead(FS,'notes.txt');await f.c.fileSearch(FS,'','notes','name',true);await f.c.fileSave(FD,'');await f.c.fileStatus(FD);
  const requests=f.fetches.filter(r=>r.path.startsWith('/api/v1/files/'));expect(requests).toHaveLength(6);
  for(const request of requests){expect(request.init).toMatchObject({method:'POST',credentials:'same-origin',cache:'no-store'});expect(new Headers(request.init?.headers).has('Soda-Connection-Id')).toBe(false);expect(JSON.parse(String(request.init?.body))).not.toHaveProperty('kind');}
 });
 it('rejects wrong response scope path search mode and document instead of accepting another target',async()=>{
  const f=fixture();await f.ready();
  f.setHttp(()=>Response.json({...fileScopeFixture(),workspace_id:FD}));await expect(f.c.fileScope(W)).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({path:'other',entries:[],limited:false,skipped:0}));await expect(f.c.fileList(FS,'')).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({...fileReadFixture(),text:'wrong bytes'}));await expect(f.c.fileRead(FS,'notes.txt')).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({...fileReadFixture(),path:'other'}));await expect(f.c.fileRead(FS,'notes.txt')).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({matches:[{path:'notes.txt',line:null,snippet:null}],limited:false,skipped:0}));await expect(f.c.fileSearch(FS,'','x','text',false)).rejects.toThrow(ProtocolError);
  f.setHttp(()=>Response.json({...fileStatusFixture(),document_id:FS}));await expect(f.c.fileStatus(FD)).rejects.toThrow(ProtocolError);await expect(f.c.fileSave(FD,'')).rejects.toEqual(new OperationError('outcome_unknown'));
 });
 it('keeps fixed readonly failures and treats server or malformed save replies as uncertain',async()=>{
  const f=fixture();await f.ready();f.setHttp(()=>Response.json({error:{code:'file_io'}},{status:503}));await expect(f.c.fileRead(FS,'notes.txt')).rejects.toEqual(new OperationError('file_io'));await expect(f.c.fileSave(FD,'')).rejects.toEqual(new OperationError('outcome_unknown'));
  f.setHttp(()=>Response.json({error:{code:'file_changed'}},{status:409}));await expect(f.c.fileRead(FS,'notes.txt')).rejects.toEqual(new OperationError('file_changed'));
  f.setHttp(()=>Response.json({error:{code:'authentication_required'}},{status:401}));await expect(f.c.fileRead(FS,'notes.txt')).rejects.toEqual(new OperationError('unauthorized'));
  f.setHttp(()=>Response.json({unexpected:true}));await expect(f.c.fileSave(FD,'')).rejects.toEqual(new OperationError('outcome_unknown'));
 });
 it('enforces declared and cumulative reply limits including small error bodies before an unfinished stream can hang',async()=>{
  const f=fixture();await f.ready();
  for(const [status,declared,read] of [[200,true,false],[200,false,false],[503,false,true]] as const){
   let cancelled=false,stream!:ReadableStreamDefaultController<Uint8Array>;
   f.setHttp(()=>new Response(new ReadableStream<Uint8Array>({start(c){stream=c;if(!declared)c.enqueue(new Uint8Array(FILE_SMALL_BYTES+1).fill(32));},cancel(){cancelled=true;}}),{status,headers:{'Content-Type':'application/json',...(declared?{'Content-Length':String(FILE_LARGE_BYTES+1)}:{})}}));
   const request=(read?f.c.fileRead(FS,'notes.txt'):f.c.fileScope(W)).catch(error=>error);
   try{await tick();expect(cancelled).toBe(true);expect(await request).toBeInstanceOf(ProtocolError);}
   finally{try{stream.close();}catch{/* Product already cancelled this bounded response. */}await request;}
  }
 });
 it('reads the maximum escaped text and verifies its actual SHA rather than truncating to a generic app limit',async()=>{
  const f=fixture();await f.ready();const text='\u0001'.repeat(FILE_TEXT_BYTES),version=createHash('sha256').update(text).digest('hex');f.setHttp(()=>Response.json({...fileReadFixture(),text,version}));expect((await f.c.fileRead(FS,'notes.txt')).text).toBe(text);
 });
 it('does not send locally invalid input or replay a save after a lost response and reconnect',async()=>{
  const f=fixture();await f.ready();await expect(f.c.fileSave(FD,'x'.repeat(FILE_TEXT_BYTES+1))).rejects.toThrow(ProtocolError);expect(f.fetches.filter(r=>r.path.endsWith('/save'))).toHaveLength(0);
  f.setHttp(()=>{throw new TypeError('private network fixture');});await expect(f.c.fileSave(FD,'')).rejects.toEqual(new OperationError('outcome_unknown'));expect(f.fetches.filter(r=>r.path.endsWith('/save'))).toHaveLength(1);
  f.setHttp(()=>Response.json({authenticated:true}));f.sockets[0]!.drop();await tick();f.sockets[1]!.frame({event:'welcome',connection_id:R});await tick();expect(f.fetches.filter(r=>r.path.endsWith('/save'))).toHaveLength(1);
 });
 it('discards a late read and a late save response from an earlier connection generation',async()=>{
  const f=fixture();await f.ready();let read!: (response:Response)=>void,save!:(response:Response)=>void;
  f.setHttp(path=>new Promise<Response>(resolve=>{if(path.endsWith('/save'))save=resolve;else read=resolve;}));const reading=f.c.fileScope(W),writing=f.c.fileSave(FD,'');const readResult=expect(reading).rejects.toEqual(new OperationError('stale_connection')),writeResult=expect(writing).rejects.toEqual(new OperationError('outcome_unknown'));await tick();f.c.dispose();read(Response.json(fileScopeFixture()));save(Response.json(fileStatusFixture('queued')));await Promise.all([readResult,writeResult]);
 });
 it('rechecks connection after asynchronous SHA verification and cancels explicit owned readonly requests',async()=>{
  const f=fixture();await f.ready();let complete!:(value:ArrayBuffer)=>void;const digest=vi.spyOn(crypto.subtle,'digest').mockImplementationOnce(()=>new Promise<ArrayBuffer>(resolve=>{complete=resolve;}));
  try{f.setHttp(()=>Response.json(fileReadFixture()));const reading=f.c.fileRead(FS,'notes.txt');const observed=expect(reading).rejects.toEqual(new OperationError('stale_connection'));await tick();expect(digest).toHaveBeenCalledOnce();f.c.dispose();complete(Uint8Array.from(Buffer.from(fileReadFixture().version,'hex')).buffer);await observed;}finally{digest.mockRestore();}
  const next=fixture();await next.ready();let abort!:()=>void;const cancelled=new Promise<void>(resolve=>{abort=resolve;});let aborted=false;
  next.setHttp((_path,init)=>new Promise((_resolve,reject)=>{init?.signal?.addEventListener('abort',()=>{aborted=true;reject(new DOMException('cancelled','AbortError'));});}));const reading=next.c.fileScope(W,cancelled),observed=expect(reading).rejects.toEqual(new OperationError('unavailable'));await tick();abort();await observed;expect(aborted).toBe(true);
 });
});

describe('pane questions on the current workspace socket', () => {
  it('fences a queued answer before socket write and reports a sent answer even if its row disappears', async () => {
    const f = fixture(true); f.hooks.questionsChanged = vi.fn(); await f.ready();
    const socket = f.sockets[0]!;
    const question = { id: P, origin: { workspace_id: W, tab_id: C, pane_id: P, run_id: R, workspace_label: '作業', tab_label: '', pane_label: null } };
    const form = { title: '確認', questions: [{ id: 'reply', type: 'text', label: '回答', required: true }] };
    socket.handler = frame => { if (frame.method === 'question_read') socket.reply(frame.id, { question, form }); };
    const selected = await f.c.readQuestion(question);
    const list = f.c.listQuestions(); await tick();
    let current = true; const sent = vi.fn();
    const answer = f.c.respondQuestion(selected, { answers: { reply: 'x' } }, { current: () => current, sent });
    const rejected = expect(answer).rejects.toMatchObject({ code: 'stale_connection' });
    current = false;
    socket.reply(socket.sent.findLast(frame => frame.method === 'question_list')!.id, { questions: [question] });
    await list; await rejected;
    expect(sent).not.toHaveBeenCalled();
    expect(socket.sent.some(frame => frame.method === 'question_respond')).toBe(false);

    current = true;
    const next = f.c.respondQuestion(selected, { answers: { reply: 'y' } }, { current: () => current, sent });
    await tick();
    expect(sent).toHaveBeenCalledTimes(1);
    const outgoing = socket.sent.findLast(frame => frame.method === 'question_respond')!;
    current = false; // a questions_changed list removed the answered row
    socket.reply(outgoing.id, { accepted: true });
    await expect(next).resolves.toBeUndefined();
  });

  it.each([false, true])('binds notifications and round trips to the current socket (scoped: %s)', async scoped => {
    const f = fixture(scoped);
    f.hooks.questionsChanged = vi.fn();
    await f.ready();
    const current = f.sockets[0]!;
    const origin = { workspace_id: W, tab_id: C, pane_id: P, run_id: R,
      workspace_label: '作業', tab_label: '', pane_label: null };
    const question = { id: P, origin };
    const form = { title: '選択', questions: [{ id: 'reply', type: 'text', label: 'あなたの回答', required: true }] };
    current.handler = request => {
      if (request.method === 'question_subscribe' || request.method === 'question_list') {
        expect(request.params).toBeUndefined();
        current.reply(request.id, { questions: [question] });
      } else if (request.method === 'question_read') {
        expect(request.params).toEqual({ id: P });
        current.reply(request.id, { question, form });
      } else {
        expect(request.method).toBe('question_respond');
        expect(request.params).toEqual({ id: P, run_id: R, action: 'answer', answers: { reply: '日本語' } });
        current.reply(request.id, { accepted: true });
      }
    };
    expect(await f.c.subscribeQuestions()).toEqual([question]);
    current.frame({ event: 'questions_changed' });
    await tick();
    expect(f.hooks.questionsChanged).toHaveBeenCalledTimes(1);
    expect(await f.c.listQuestions()).toEqual([question]);
    const selected = await f.c.readQuestion(question);
    await expect(f.c.respondQuestion(selected, { answers: { reply: '日本語' } })).resolves.toBeUndefined();
    f.c.dispose();
    current.frame({ event: 'questions_changed' });
    await tick();
    expect(f.hooks.questionsChanged).toHaveBeenCalledTimes(1);
  });

  it('does not register a scoped client without the question hook', async () => {
    const f = fixture(true);
    await f.ready();
    await expect(f.c.subscribeQuestions()).rejects.toEqual(new OperationError('unavailable'));
    expect(f.sockets[0]!.sent.some(request => request.method === 'question_subscribe')).toBe(false);
  });

  it('drops a stale scoped read and blocks a queued read on physical rebind', async () => {
    const f = fixture(true); f.hooks.questionsChanged = vi.fn(); await f.ready();
    const socket = f.sockets[0]!;
    socket.handler = () => {};
    let current = true;
    const first = f.c.listQuestions({ current: () => current }); await tick();
    const waiting = expect(first).rejects.toMatchObject({ code: 'stale_connection' });
    current = false;
    socket.reply(socket.sent.findLast(frame => frame.method === 'question_list')!.id, { questions: [] });
    await waiting;

    const blocker = f.c.listQuestions(); await tick();
    const queued = f.c.subscribeQuestions();
    const rejected = expect(queued).rejects.toMatchObject({ code: 'stale_connection' });
    f.setBinding({});
    socket.reply(socket.sent.findLast(frame => frame.method === 'question_list')!.id, { questions: [] });
    await expect(blocker).rejects.toMatchObject({ code: 'stale_connection' });
    await rejected;
    expect(socket.sent.some(frame => frame.method === 'question_subscribe')).toBe(false);
  });

  it('drops a queued receipt after a physical rebind and never resends its answer', async () => {
    const f = fixture(true);
    f.hooks.questionsChanged = vi.fn();
    await f.ready();
    const old = f.sockets[0]!;
    const question = { id: P, origin: { workspace_id: W, tab_id: C, pane_id: P, run_id: R,
      workspace_label: '作業', tab_label: '', pane_label: null } };
    const form = { title: '確認', questions: [{ id: 'reply', type: 'text', label: '回答', required: true }] };
    old.handler = request => {
      if (request.method === 'question_read') old.reply(request.id, { question, form });
    };
    const selected = await f.c.readQuestion(question);
    const sending = f.c.respondQuestion(selected, { answers: { reply: '一回' } });
    const observed = expect(sending).rejects.toMatchObject({ code: 'stale_connection' });
    await tick();
    const answer = old.sent.find(frame => frame.method === 'question_respond')!;
    expect(answer.params?.answers).toEqual({ reply: '一回' });
    old.reply(answer.id, { accepted: true });
    f.setBinding({});
    await observed;
    old.frame({ event: 'questions_changed' });
    old.drop();
    await tick();
    const current = f.sockets[1]!;
    current.frame({ event: 'welcome', connection_id: R });
    await tick();
    expect(f.c.phase).toBe('ready');
    expect(f.hooks.questionsChanged).not.toHaveBeenCalled();
    expect(current.sent.some(frame => frame.method === 'question_respond')).toBe(false);
  });
});

describe('preview viewer permissions on the original socket', () => {
  const target = { workspace_id: W, pane_id: P, run_id: R, view_id: C };

  it('retires its exact connection when a changed response leaves removal uncertain', async () => {
    const f = fixture();
    await f.selected();
    const original = f.sockets[0]!, epoch = f.c.appGeneration;
    original.handler = request => {
      if (request.method === 'preview_watch') original.reply(request.id, { viewer_id: P, helper_connected: false });
      if (request.method === 'preview_unwatch') original.frame({ id: request.id, error: { code: 'preview_changed' } });
    };
    await expect(f.c.watchPreviewViewer(epoch, target)).resolves.toEqual({ id: P, helperConnected: false });
    const outcome = await f.c.unwatchPreviewViewer(epoch, target).catch(error => error);
    expect(original.closed).toBe(true);
    expect(outcome).toMatchObject({ code: 'preview_changed' });
    await tick();
    expect(f.c.appGeneration).not.toBe(epoch);
    expect(f.sockets.at(-1)!.sent.some(request => request.method.startsWith('preview_'))).toBe(false);
  });

  it('drops a queued renewal for a closed view and still sends its release', async () => {
    const f = fixture(true);
    await f.ready();
    const original = f.sockets[0]!, epoch = f.c.appGeneration;
    original.handler = request => {
      if (request.method === 'preview_watch') original.reply(request.id, { viewer_id: P, helper_connected: false });
      if (request.method === 'preview_unwatch') original.reply(request.id, { removed: true });
    };
    await expect(f.c.watchPreviewViewer(epoch, target)).resolves.toEqual({ id: P, helperConnected: false });
    let send!: () => void;
    f.setSleep(() => new Promise<void>(resolve => { send = resolve; }));
    let open = true;
    const renewal = f.c.watchPreviewViewer(epoch, target, P, () => open).catch(error => error);
    await tick();
    open = false;
    const removal = f.c.unwatchPreviewViewer(epoch, target);
    f.setSleep(async () => {});
    send();
    await removal;
    expect(original.sent.filter(request => request.method.startsWith('preview_')).map(request => request.method))
      .toEqual(['preview_watch', 'preview_unwatch']);
    expect(await renewal).toMatchObject({ code: 'stale_view' });
    expect(original.closed).toBe(false);
  });
});

describe('managed preview uses the captured operator and display sockets', () => {
  const remote = { machine_id: V, scope_id: W, connection_id: R, view_id: C };
  const target = { workspace_id: W, pane_id: P, run_id: R, view_id: C };
  const locator = { id: V, origin: `http://p${'1'.repeat(32)}.localhost:54443` };
  const proof = { id: V, secret: 'A'.repeat(43) };
  const binding = 'Q'.repeat(42) + 'E';
  const current = () => true;

  it('sends A’s binding once to B and keeps helper control on A', async () => {
    const a = fixture(), b = fixture(true);
    await a.ready();
    await b.ready();
    const operator = { connection: a.c.previewConnection(a.c.appGeneration), remote, current };
    const display = b.c.previewConnection(b.c.appGeneration);
    const aSocket = a.sockets[0]!, bSocket = b.sockets[0]!;
    aSocket.handler = request => {
      if (request.method === 'preview_helper_bind') aSocket.reply(request.id, { binding });
      if (request.method === 'preview_helper_probe') aSocket.reply(request.id, { ...locator, url: locator.origin + '/probe' });
      if (request.method === 'preview_helper_start') aSocket.reply(request.id, {});
    };
    bSocket.handler = request => {
      if (request.method === 'preview_watch') bSocket.reply(request.id, { viewer_id: P, helper_connected: false });
      if (request.method === 'preview_unwatch') bSocket.reply(request.id, { removed: true });
    };
    expect(await a.c.bindPreviewHelper(operator, current)).toBe(binding);
    await b.c.watchPreviewViewer(display.epoch, target, undefined, current, display, binding);
    await b.c.watchPreviewViewer(display.epoch, target, P, current, display);
    expect(await a.c.probePreviewHelper(operator, P, current)).toEqual({ ...locator, url: locator.origin + '/probe' });
    await a.c.startPreviewHelper(operator, P, current, proof);
    await b.c.unwatchPreviewViewer(display.epoch, target, display, P);
    await expect(b.c.startPreviewHelper({ connection: display, remote, current }, P, current))
      .rejects.toMatchObject({ code: 'stale_connection' });

    expect(aSocket.sent.filter(request => request.method.startsWith('preview_')).map(request => request.params)).toEqual([
      { remote }, { remote, viewer_id: P }, { remote, viewer_id: P, proof },
    ]);
    expect(bSocket.sent.filter(request => request.method.startsWith('preview_')).map(request => request.params)).toEqual([
      { ...target, binding }, { ...target, expected_viewer: P }, { ...target, expected_viewer: P },
    ]);
  });

  it('allows Stop to dispatch while a local Start is waiting', async () => {
    const f = fixture();
    await f.ready();
    const connection = f.c.previewConnection(f.c.appGeneration);
    const operator = { connection, current };
    const socket = f.sockets[0]!;
    socket.handler = request => {
      if (request.method === 'preview_helper_stop') socket.reply(request.id, {});
    };
    const pending = f.c.startPreviewHelper(operator, P, current);
    await tick();
    const start = socket.sent.find(request => request.method === 'preview_helper_start')!;
    expect(start.params).toEqual({ viewer_id: P });
    await f.c.stopPreviewHelper(operator, P);
    expect(socket.sent.find(request => request.method === 'preview_helper_stop')?.params).toEqual({ viewer_id: P });
    socket.reply(start.id, {});
    await pending;
  });

  it('does not adopt a retired operator result or send old cleanup on its replacement', async () => {
    const f = fixture();
    await f.ready();
    let selected = true;
    const original = f.sockets[0]!, generation = f.c.appGeneration;
    original.handler = () => {};
    const old = { connection: f.c.previewConnection(generation), remote, current: () => selected };
    const pending = f.c.probePreviewHelper(old, P, current);
    const discarded = expect(pending).rejects.toMatchObject({ code: 'stale_connection' });
    await tick();
    const request = original.sent.find(frame => frame.method === 'preview_helper_probe')!;
    selected = false;
    original.reply(request.id, { ...locator, url: locator.origin + '/probe' });
    await discarded;

    original.drop();
    await tick();
    const replacement = f.sockets[1]!;
    replacement.frame({ event: 'welcome', connection_id: C });
    await tick();
    expect(f.c.appGeneration).not.toBe(generation);
    await expect(f.c.stopPreviewHelper(old, P)).rejects.toMatchObject({ code: 'stale_connection' });
    replacement.handler = request => {
      if (request.method === 'preview_helper_start') replacement.reply(request.id, {});
    };
    const renewed = { connection: f.c.previewConnection(f.c.appGeneration), remote, current };
    await f.c.startPreviewHelper(renewed, P, current);
    expect(replacement.sent.filter(frame => frame.method.startsWith('preview_helper_')).map(frame => frame.method))
      .toEqual(['preview_helper_start']);
  });

  it('keeps the operator socket alive when a retired preview request expires and replies late', async () => {
    vi.useFakeTimers();
    const f = fixture();
    await f.ready();
    const socket = f.sockets[0]!;
    socket.handler = () => {};
    const connection = f.c.previewConnection(f.c.appGeneration);
    let open = true;
    const abandoned = f.c.probePreviewHelper({ connection, remote, current }, P, () => open).catch(error => error);
    await tick();
    const request = socket.sent.find(frame => frame.method === 'preview_helper_probe')!;
    open = false;
    await vi.advanceTimersByTimeAsync(15_001);
    await expect(abandoned).resolves.toMatchObject({ code: 'stale_connection' });
    socket.reply(request.id, { ...locator, url: locator.origin + '/probe' });
    await tick();
    expect(f.sockets).toHaveLength(1);
    expect(socket.closed).toBe(false);
    socket.handler = frame => {
      if (frame.method === 'preview_helper_start') socket.reply(frame.id, {});
    };
    await f.c.startPreviewHelper({ connection, remote, current }, P, current);
  });

  it('rejects a Locator with a line terminator after its origin', () => {
    const origin = locator.origin + '\n';
    expect(() => previewHelperProbe({ ...locator, origin, url: origin + '/probe' })).toThrow(ProtocolError);
  });
});

describe('current preview application and navigation', () => {
  const target = { workspace_id: W, pane_id: P, run_id: R };
  const app = { ...target, id: C, generation: V, name: '開発画面', port: 5173, state: 'registered' as const };
  const view = { viewer_id: P, request_id: W };
  const origin = `http://p${'1'.repeat(32)}.localhost:54443`;
  const endpoint = () => ({ request_id: W, origin, url: `${origin}/.soda-preview/bootstrap#${'a'.repeat(43)}`,
    expires_at_ms: Date.now() + 60_000 });
  const live = () => true;

  it('reads a matching running pane through the captured scoped HTTP route and rejects malformed or wrong-pane status', async () => {
    const { MachineTransport } = await import('../src/machine-scope');
    const { machineScope } = await import('../src/machine-model');
    const f=fixture(),socket=new FakeSocket();
    const status={pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null};
    let result:unknown=status;
    const fetcher=vi.fn<typeof fetch>().mockImplementation(async path=>Response.json(String(path).endsWith('/session')?{authenticated:true}:result));
    const scope=machineScope({scope_id:W,runtime_id:T,machine_id:P,profile_generation:R,connection_id:C,peer_instance_id:FD,capabilities:['workspace-v1','terminal-v1']});
    socket.handler=request=>queueMicrotask(()=>socket.reply(request.id,request.method==='state_read'?domain():{pong:true}));
    f.c.installTarget(f.c.retireTarget(),{kind:'machine',transport:new MachineTransport(scope,fetcher,()=>socket)});
    await f.c.start();socket.frame({event:'welcome',connection_id:C});await vi.waitFor(()=>expect(f.c.phase).toBe('ready'));
    const owner=f.c.previewConnection(f.c.appGeneration);
    await expect(f.c.previewPaneStatus(owner,P,live)).resolves.toEqual(status);
    const call=fetcher.mock.calls.find(([path])=>String(path).endsWith(`/panes/${P}/status`));
    expect(call?.[0]).toBe(`/api/v1/machine-channels/${W}/api/v1/panes/${P}/status`);
    expect(new Headers(call?.[1]?.headers).get('Soda-Machine-Connection-Id')).toBe(C);
    expect(f.fetches).toHaveLength(0);
    result={...status,run_id:'not-a-uuid'};
    await expect(f.c.previewPaneStatus(owner,P,live)).rejects.toBeInstanceOf(ProtocolError);
    result={...status,pane_id:W};
    await expect(f.c.previewPaneStatus(owner,P,live)).rejects.toBeInstanceOf(ProtocolError);
  });

  it('rejects delayed status after view retirement or owner change without using root fetch', async () => {
    const { MachineTransport } = await import('../src/machine-scope');
    const { machineScope } = await import('../src/machine-model');
    const f=fixture(),socket=new FakeSocket();let finish!:(response:Response)=>void;
    const fetcher=vi.fn<typeof fetch>().mockImplementation(path=>String(path).endsWith('/session')?Promise.resolve(Response.json({authenticated:true})):new Promise(resolve=>{finish=resolve;}));
    const scope=machineScope({scope_id:W,runtime_id:T,machine_id:P,profile_generation:R,connection_id:C,peer_instance_id:FD,capabilities:['workspace-v1','terminal-v1']});
    socket.handler=request=>queueMicrotask(()=>socket.reply(request.id,request.method==='state_read'?domain():{pong:true}));
    f.c.installTarget(f.c.retireTarget(),{kind:'machine',transport:new MachineTransport(scope,fetcher,()=>socket)});
    await f.c.start();socket.frame({event:'welcome',connection_id:C});await vi.waitFor(()=>expect(f.c.phase).toBe('ready'));
    const owner=f.c.previewConnection(f.c.appGeneration),status={pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null};
    let visible=true;const abandoned=f.c.previewPaneStatus(owner,P,()=>visible);visible=false;finish(Response.json(status));
    await expect(abandoned).rejects.toMatchObject({code:'stale_view'});
    const old=f.c.previewPaneStatus(owner,P,live);f.c.installTarget(f.c.retireTarget(),{kind:'local'});finish(Response.json(status));
    await expect(old).rejects.toMatchObject({code:'stale_connection'});
    expect(f.fetches).toHaveLength(0);
  });

  it('sends replace only for an explicit replacement registration', async () => {
    const f=fixture(true);await f.ready();const owner=f.c.previewConnection(f.c.appGeneration),socket=f.sockets[0]!;
    socket.handler=request=>socket.reply(request.id,{app});
    await f.c.registerPreviewApp(owner,target,app.name,app.port,live);
    await f.c.registerPreviewApp(owner,target,app.name,app.port,live,true);
    expect(socket.sent.filter(request=>request.method==='preview_register').map(request=>request.params)).toEqual([
      {...target,name:app.name,port:app.port}, {...target,name:app.name,port:app.port,replace:true},
    ]);
  });

  it('uses the current target, candidate generation and exact view for opening', async () => {
    const f = fixture(true);
    await f.ready();
    const connection = f.c.previewConnection(f.c.appGeneration);
    const socket = f.sockets[0]!;
    let observed = false;
    socket.handler = ({ id, method }) => {
      const replies: Record<string, unknown> = {
        preview_list: { apps: [app] },
        preview_register: { app },
        preview_prepare: { request_id: W },
        preview_offer_list: { offers: [{ request_id: W, app, status: 'ready' }] },
        preview_offer_get: endpoint(),
        preview_view_readiness: { read: observed },
        preview_view_accept: { request_id: W, status: 'view_opened' },
        preview_view_close: { removed: true },
      };
      socket.reply(id, replies[method]);
    };
    expect(await f.c.listPreviewApps(connection, target, live)).toEqual([app]);
    expect(await f.c.registerPreviewApp(connection, target, ` ${app.name} `, app.port, live)).toEqual(app);
    expect(await f.c.preparePreview(connection, target, app, view.viewer_id, live)).toBe(view.request_id);
    expect(await f.c.listPreviewOffers(connection, target, view.viewer_id, live)).toEqual([{ request_id: W, app, status: 'ready' }]);
    expect(await f.c.getPreviewEndpoint(connection, view, live)).toMatchObject({ origin });
    expect(await f.c.readPreviewNavigation(connection, view, R, live)).toBe(false);
    observed = true;
    expect(await f.c.readPreviewNavigation(connection, view, R, live)).toBe(true);
    expect(await f.c.acceptPreview(connection, view, live, live)).toBe(true);
    await f.c.closePreview(connection, view);
    expect(socket.sent.filter(frame => frame.method.startsWith('preview_')).map(frame => [frame.method, frame.params])).toEqual([
      ['preview_list', target], ['preview_register', { ...target, name: app.name, port: app.port }],
      ['preview_prepare', { ...target, id: app.id, expected_generation: app.generation, viewer_id: view.viewer_id }],
      ['preview_offer_list', { viewer_id: view.viewer_id }], ['preview_offer_get', view],
      ['preview_view_readiness', { ...view, navigation_id: R }], ['preview_view_readiness', { ...view, navigation_id: R }],
      ['preview_view_accept', view], ['preview_view_close', view],
    ]);
  });

  it.each([
    ['different request', () => ({ ...endpoint(), request_id: C })],
    ['different port', () => ({ ...endpoint(), url: endpoint().url.replace(':54443', ':54442') })],
    ['extra query', () => ({ ...endpoint(), url: endpoint().url.replace('#', '?x=1#') })],
    ['foreign origin', () => ({ ...endpoint(), origin: 'https://other.example' })],
    ['extra key', () => ({ ...endpoint(), raw: true })],
  ] as const)('rejects an endpoint with %s', async (_case, invalid) => {
    const f = fixture();
    await f.ready();
    const socket = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    socket.handler = ({ id }) => socket.reply(id, invalid());
    await expect(f.c.getPreviewEndpoint(connection, view, live)).rejects.toBeInstanceOf(ProtocolError);
  });

  it('expires at equality while keeping the original socket for cleanup', async () => {
    const f = fixture();
    await f.ready();
    const socket = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    socket.handler = ({ id, method }) => socket.reply(id,
      method === 'preview_offer_get' ? { ...endpoint(), expires_at_ms: Date.now() } : { removed: true });
    await expect(f.c.getPreviewEndpoint(connection, view, live)).rejects.toMatchObject({ code: 'preview_expired' });
    await f.c.closePreview(connection, view);
    expect(socket.closed).toBe(false);
  });

  it('cancels a late preparation before dispatching other ready work for a closed view', async () => {
    const f = fixture(true);
    await f.ready();
    const socket = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    let current = true;
    socket.handler = ({ id, method }) => { if (method === 'preview_cancel_prepare') socket.reply(id, { removed: true }); };
    const opening = f.c.preparePreview(connection, target, app, P, () => current);
    await tick();
    const prepared = socket.sent.at(-1)!;
    expect(prepared.method).toBe('preview_prepare');
    const queued = f.c.readPreviewNavigation(connection, view, R, () => current).catch(error => error);
    current = false;
    socket.reply(prepared.id, { request_id: W });
    await f.c.cancelPreview(connection, await opening);
    expect(await queued).toMatchObject({ code: 'stale_view' });
    expect(socket.sent.at(-1)).toMatchObject({ method: 'preview_cancel_prepare', params: { request_id: W } });
    expect(socket.sent.every(frame => frame.method !== 'preview_view_readiness')).toBe(true);
  });

  it('drops a pending endpoint and its cleanup when the machine binding changes', async () => {
    const f = fixture(true);
    await f.ready();
    const socket = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    socket.handler = () => {};
    const opening = f.c.getPreviewEndpoint(connection, view, live).catch(error => error);
    await tick();
    const get = socket.sent.at(-1)!;
    f.setBinding({});
    socket.reply(get.id, endpoint());
    expect(await opening).toMatchObject({ code: 'stale_connection' });
    await f.c.closePreview(connection, view);
    expect(socket.sent.at(-1)?.method).toBe('preview_offer_get');
    expect(socket.closed).toBe(false);
  });

  it('never accepts the preview connection of another client with the same epoch', async () => {
    const old = fixture(), next = fixture();
    await old.ready();
    await next.ready();
    const connection = old.c.previewConnection(old.c.appGeneration);
    expect(next.c.appGeneration).toBe(connection.epoch);
    await expect(next.c.getPreviewEndpoint(connection, view, live)).rejects.toMatchObject({ code: 'stale_connection' });
    await next.c.closePreview(connection, view);
    expect(next.sockets[0]!.sent.filter(request => request.method.startsWith('preview_'))).toEqual([]);
  });

  it('cannot send a readiness request queued before the scope is replaced', async () => {
    const f = fixture(true);
    await f.ready();
    const original = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    let sleep!: () => void;
    f.setSleep(() => new Promise<void>(resolve => { sleep = resolve; }));
    const reading = f.c.readPreviewNavigation(connection, view, R, live).catch(error => error);
    await tick();
    f.setBinding({});
    sleep();
    expect(await reading).toMatchObject({ code: 'stale_connection' });
    expect(original.sent.filter(request => request.method === 'preview_view_readiness')).toEqual([]);
  });

  it('defers a queued preview accept when hidden and preserves an already sent reply', async () => {
    const f = fixture(true);
    await f.ready();
    const socket = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    socket.handler = () => {};
    let release!: () => void, shown = true;
    const visible = () => shown;
    f.setSleep(() => new Promise<void>(resolve => { release = resolve; }));
    const queued = f.c.acceptPreview(connection, view, live, visible);
    await tick();
    shown = false;
    release();
    await tick();
    const early = socket.sent.find(request => request.method === 'preview_view_accept');
    if (early) socket.reply(early.id, { request_id: view.request_id, status: 'view_opened' });
    expect(early).toBeUndefined();
    await expect(queued).resolves.toBe(false);

    shown = true;
    f.setSleep(async () => {});
    const sent = f.c.acceptPreview(connection, view, live, visible);
    await tick();
    const accept = socket.sent.at(-1)!;
    expect(accept).toMatchObject({ method: 'preview_view_accept', params: view });
    shown = false;
    socket.reply(accept.id, { request_id: view.request_id, status: 'view_opened' });
    await expect(sent).resolves.toBe(true);
    expect(socket.sent.filter(request => request.method === 'preview_view_accept')).toHaveLength(1);
  });

  it('does not apply a reply or release an old view through the next physical socket', async () => {
    const f = fixture();
    await f.ready();
    const old = f.sockets[0]!, connection = f.c.previewConnection(f.c.appGeneration);
    const deliverOldFrame = old.onmessage!;
    old.handler = () => {};
    const reading = f.c.getPreviewEndpoint(connection, view, live).catch(error => error);
    await tick();
    const get = old.sent.at(-1)!;
    expect(get.method).toBe('preview_offer_get');
    old.drop();
    await tick();
    const active = f.sockets[1]!;
    active.frame({ event: 'welcome', connection_id: R });
    await tick();
    expect(f.c.phase).toBe('ready');
    expect(f.c.appGeneration).not.toBe(connection.epoch);
    const fresh = f.c.previewConnection(f.c.appGeneration);
    active.handler = () => {};
    const freshReading = f.c.getPreviewEndpoint(fresh, view, live);
    await tick();
    const freshRequest = active.sent.at(-1)!;
    expect(freshRequest.method).toBe('preview_offer_get');
    deliverOldFrame(new MessageEvent('message', { data: JSON.stringify({ id: get.id, result: endpoint() }) }));
    await tick();
    expect(f.c.phase).toBe('ready');
    expect(active.closed).toBe(false);
    active.reply(freshRequest.id, endpoint());
    await expect(freshReading).resolves.toMatchObject({ request_id: W });
    expect(await reading).toBeInstanceOf(OperationError);
    await f.c.closePreview(connection, view);
    expect(active.sent.filter(request => request.method.startsWith('preview_'))).toEqual([freshRequest]);
  });

});

describe('notification requests on the management socket', () => {
  it('retains a sent decision receipt after a shared push retires its UI owner', async () => {
    const f = fixture(); await f.ready(); const socket = f.sockets[0]!;
    const normal = socket.handler; let current = true;
    socket.handler = request => { if (request.method !== 'notification_update') normal(request); };
    const decision = { workspace_id: W, pane_id: P, run_id: R, notice_id: C, status: 'resolved' as const };
    const work = f.c.updateDecision(decision, () => current);
    await tick(); const request = socket.sent.find(frame => frame.method === 'notification_update')!;
    expect(request).toBeDefined(); current = false;
    socket.reply(request.id, { revision: '1', record: { ...decision, kind: 'waiting', at: 1 } });
    await expect(work).resolves.toMatchObject({ revision: 1n, record: decision });
    expect(socket.sent.filter(frame => frame.method === 'notification_update')).toHaveLength(1);
    expect(f.c.phase).toBe('ready');
  });
  it('uses a local socket for inbox watch, exact unwatch, and pushed snapshots', async () => {
    const f = fixture(); const packets = vi.fn(); f.hooks.notifications = packets; await f.ready();
    const socket = f.sockets[0]!;
    const original = socket.handler;
    socket.handler = request => {
      if (request.method === 'notification_inbox_subscribe') socket.reply(request.id, { watch_id: C, revision: '1', notices: [] });
      else if (request.method === 'notification_inbox_unsubscribe') socket.reply(request.id, { watch_id: C });
      else original(request);
    };
    expect((await f.c.subscribeInbox(C, () => true)).watch_id).toBe(C);
    socket.frame({ event: 'notification_inbox_changed', watch_id: C, revision: '2', notices: [] });
    await tick();
    expect(packets).toHaveBeenCalledWith({ type: 'inbox', snapshot: { watch_id: C, revision: 2n, notices: [] } });
    await f.c.unsubscribeInbox(C, () => true);
    expect(socket.sent.findLast(frame => frame.method === 'notification_inbox_unsubscribe')?.params).toEqual({ watch_id: C });
    await expect(f.c.unsubscribeInbox(C, () => false)).rejects.toMatchObject({ code: 'stale_connection' });
    expect(socket.sent.filter(frame => frame.method === 'notification_inbox_unsubscribe')).toHaveLength(1);
  });

  it('does not subscribe inbox over a scoped bridge', async () => {
    const f = fixture(true); await f.ready();
    await expect(f.c.subscribeInbox(C, () => true)).rejects.toMatchObject({ code: 'stale_connection' });
    expect(f.sockets[0]!.sent.some(frame => frame.method === 'notification_inbox_subscribe')).toBe(false);
  });
  it('can select a newer live watch while the first reply is held and drops invalidated writes before send', async () => {
    const f = fixture();
    await f.ready();
    const socket = f.sockets[0]!;
    const original = socket.handler;
    const live: Sent[] = [];
    socket.handler = request => {
      if (request.method === 'notification_live_subscribe') live.push(request);
      else original(request);
    };
    const first = f.c.subscribeLive(W, C, () => true);
    await tick();
    expect(live).toHaveLength(1);
    const newer = f.c.subscribeLive(W, R, () => true);
    await tick();
    expect(live).toHaveLength(2);
    socket.reply(live[1]!.id, { workspace_id: W, watch_id: R, revision: '1', notices: [] });
    expect((await newer).watch_id).toBe(R);
    socket.reply(live[0]!.id, { workspace_id: W, watch_id: C, revision: '1', notices: [] });
    expect((await first).watch_id).toBe(C);
    await expect(f.c.updateDecision({
      workspace_id: W, pane_id: P, run_id: R, notice_id: C, status: 'resolved',
    }, () => false)).rejects.toMatchObject({ code: 'stale_connection' });
    expect(socket.sent.some(request => request.method === 'notification_update')).toBe(false);
    expect(f.c.phase).toBe('ready');
  });
});

describe('native desktop settings',()=>{
 const snapshot={revision:null,policy:{enabled:false,allowInput:false,allowClipboard:false},canConfigure:false,supported:true,nativePlatform:'linux-portal'};
 it('uses strict server authority and rejects malformed metadata and oversized responses',async()=>{
  const f=fixture();await f.ready();f.setHttp(()=>Response.json(snapshot));
  await expect(f.c.getDesktopSettings()).resolves.toEqual(snapshot);
  f.setHttp(()=>Response.json({...snapshot,canConfigure:'yes'}));await expect(f.c.getDesktopSettings()).rejects.toThrow();
  f.setHttp(()=>new Response(' '.repeat(5000),{headers:{'content-type':'application/json'}}));await expect(f.c.getDesktopSettings()).rejects.toThrow();
 });
 it('reports a lost or malformed accepted write as unknown and does not retry',async()=>{
  const f=fixture();await f.ready();let count=0;
  f.setHttp(()=>{count++;return Response.json({...snapshot,canConfigure:'invalid'});});
  await expect(f.c.setDesktopSettings(null,{enabled:true,allowInput:false,allowClipboard:false})).rejects.toMatchObject({code:'outcome_unknown'});expect(count).toBe(1);
  f.setHttp(()=>{count++;throw Error('network');});
  await expect(f.c.setDesktopSettings(null,{enabled:false,allowInput:false,allowClipboard:false})).rejects.toMatchObject({code:'outcome_unknown'});expect(count).toBe(2);
 });
});

describe('conversation summary on the current management socket', () => {
  const pane = { workspace_id: W, pane_id: P, run_id: R };
  const source = { kind: 'claude', session_id: 'pane-session' } as const;
  const settings = { kind: 'codex', model: 'example-model', effort: 'medium' } as const;
  const summary = { ...settings, source_kind: source.kind, source_session_id: source.session_id,
    session_id: null, text: 'Saved summary', updated_at_ms: 1000, stale: true, partial: true };
  const current = () => true;

  function hold(socket: FakeSocket, ...methods: string[]) {
    const normal = socket.handler;
    socket.handler = request => { if (!methods.includes(request.method)) normal(request); };
    return (method: string) => socket.sent.filter(request => request.method === method).at(-1)!;
  }

  it('reads and saves local summary settings and receives committed changes', async () => {
    const f = fixture(), changed = vi.fn();
    f.hooks.summarySettingsChanged = changed;
    await f.ready();
    const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_summary_settings_get', 'agent_summary_settings_set');
    const read = f.c.readSummarySettings(current);
    await tick();
    expect(frame('agent_summary_settings_get').params).toEqual({});
    socket.reply(frame('agent_summary_settings_get').id, { revision: null, settings: null });
    await expect(read).resolves.toEqual({ revision: null, settings: null });
    const saved = { ...settings, notification_summary: true, auto_update: true };
    const write = f.c.saveSummarySettings(null, saved, current);
    await tick();
    expect(frame('agent_summary_settings_set').params).toEqual({ expected_revision: null, settings: saved });
    socket.frame({ event: 'agent_summary_settings_changed', revision: C, settings: saved });
    socket.reply(frame('agent_summary_settings_set').id, { revision: C, settings: saved });
    await expect(write).resolves.toEqual({ revision: C, settings: saved });
    await tick();
    expect(changed).toHaveBeenCalledExactlyOnceWith({ revision: C, settings: saved });
  });

  it('requires the shared automatic-update boolean and never guesses a missing value', () => {
    const valid = { ...settings, notification_summary: true, auto_update: false };
    expect(savedSummarySettings(valid)).toEqual(valid);
    expect(savedSummarySettings({ ...valid, auto_update: true }).auto_update).toBe(true);
    const { auto_update: _missing, ...old } = valid;
    expect(() => savedSummarySettings(old)).toThrow();
    expect(() => savedSummarySettings({ ...valid, auto_update: 'true' })).toThrow();
    expect(() => savedSummarySettings({ ...valid, unexpected: true })).toThrow();
  });

  it('reads only the exact reported pane and preserves Copilot session spelling', async () => {
    const f = fixture(); await f.ready();
    const mixed = 'F273b50F-f048-4947-81e0-68c86D4f239d';
    f.setHttp(() => Response.json({version:1,...pane,status:'reported',agent:{engine:'copilot',session_id:mixed,source:'resume'}}));
    await expect(f.c.reportedSession(pane, current)).resolves.toEqual({kind:'copilot',session_id:mixed});
    f.setHttp(() => Response.json({version:1,...pane,run_id:W,status:'reported',agent:{engine:'copilot',session_id:mixed,source:'resume'}}));
    await expect(f.c.reportedSession(pane, current)).rejects.toThrow();
  });
  it('records an accepted note save before a lost reply without retrying', async () => {
    const f = fixture(); await f.ready(); const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_session_note_save');
    const source = {kind:'codex', session_id:'session-1', report_revision:C} as const;
    const sent = vi.fn();
    const save = f.c.saveSessionNote(pane, source, {title:'draft',body:'body',group:'',tags:[]}, undefined, current, sent);
    await tick(); expect(sent).toHaveBeenCalledOnce();
    socket.drop(); await expect(save).rejects.toBeDefined();
    expect(socket.sent.filter(r => r.method === 'agent_session_note_save')).toHaveLength(1);
    expect(frame('agent_session_note_save').params).toMatchObject({source, fields:{title:'draft'}});
  });
  it('requests pane-independent summary model options with explicit refresh', async () => {
    const f = fixture(); await f.ready(); const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_summary_model_options');
    const request = f.c.readSummaryModelOptions('codex', true, current); await tick();
    expect(frame('agent_summary_model_options').params).toEqual({kind:'codex', refresh:true});
    const catalog = {kind:'codex', source:'cli', checked_at_ms:1000, models:[]};
    socket.reply(frame('agent_summary_model_options').id, catalog);
    await expect(request).resolves.toEqual(catalog);
  });
  it('clears summary settings with the current revision and keeps the new revision', async () => {
    const f = fixture(); await f.ready(); const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_summary_settings_set');
    const clear = f.c.saveSummarySettings(C, null, current); await tick();
    expect(frame('agent_summary_settings_set').params).toEqual({expected_revision:C, settings:null});
    socket.reply(frame('agent_summary_settings_set').id, {revision:W, settings:null});
    await expect(clear).resolves.toEqual({revision:W, settings:null});
  });
  it('keeps the opaque conversation cursor and rejects a changed source', async () => {
    const f = fixture(); await f.ready(); const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_conversation');
    const cursor = {offset:1, revision:'a'.repeat(64)};
    const request = f.c.readConversationPage(pane, source, cursor, current); await tick();
    expect(frame('agent_conversation').params).toEqual({...pane,...source,cursor});
    const end = {offset:10,revision:'b'.repeat(64)};
    socket.reply(frame('agent_conversation').id, {...source,messages:[{id:'claude:pane-session:1',role:'user',text:'hello'}],end,next:end,partial:false});
    await expect(request).resolves.toMatchObject({end,next:end});
  });

  it('associates the source notification and cached result with the exact request', async () => {
    const f = fixture(true), changed = vi.fn();
    f.hooks.summarySourceChanged = changed;
    await f.ready();
    const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_conversation_source_watch', 'agent_summary_cached');
    const watch = f.c.watchSummarySource(pane, C, current);
    await tick();
    expect(frame('agent_conversation_source_watch').params).toEqual({ ...pane, subscription_id: C });
    socket.reply(frame('agent_conversation_source_watch').id, { subscription_id: C, source });
    await expect(watch).resolves.toEqual(source);
    socket.frame({ event: 'agent_conversation_source_changed', subscription_id: C });
    await tick();
    expect(changed).toHaveBeenCalledExactlyOnceWith(C);

    let currentSelection = true;
    const stale = f.c.readConversationSummary(pane, source, () => currentSelection).catch(error => error);
    await tick();
    const request = frame('agent_summary_cached');
    currentSelection = false;
    const nextSource = f.c.watchSummarySource(pane, R, current);
    await tick();
    const replacement = frame('agent_conversation_source_watch');
    expect(replacement.params).toEqual({ ...pane, subscription_id: R });
    socket.reply(replacement.id, { subscription_id: R, source: null });
    await expect(nextSource).resolves.toBeNull();
    socket.reply(request.id, { summary });
    expect(await stale).toMatchObject({ code: 'stale_connection' });
    const fresh = f.c.readConversationSummary(pane, source, current);
    await tick();
    socket.reply(frame('agent_summary_cached').id, { summary });
    await expect(fresh).resolves.toEqual(summary);
    expect(socket.closed).toBe(false);
  });

  it('uses Copilot only as a strict source for the existing runner and fences late results', async () => {
    const f=fixture(true);await f.ready();const socket=f.sockets[0]!;
    const frame=hold(socket,'agent_conversation_source_watch','agent_summary_cached','agent_summary');
    const copilot={kind:'copilot',session_id:'ab000000-0000-4000-8000-000000000001'} as const;
    const resultSummary={...summary,source_kind:copilot.kind,source_session_id:copilot.session_id};
    const watching=f.c.watchSummarySource(pane,C,current);await tick();
    socket.reply(frame('agent_conversation_source_watch').id,{subscription_id:C,source:copilot});
    await expect(watching).resolves.toEqual(copilot);
    const cached=f.c.readConversationSummary(pane,copilot,current);await tick();
    expect(frame('agent_summary_cached').params).toEqual({...pane,...copilot});
    socket.reply(frame('agent_summary_cached').id,{summary:resultSummary});await expect(cached).resolves.toEqual(resultSummary);
    let currentSource=true;
    const stale=f.c.generateConversationSummary(pane,copilot,settings,'update',()=>currentSource,new AbortController().signal,()=>{}).catch(e=>e);
    await tick();const sent=frame('agent_summary');expect(sent.params).toEqual({...pane,...copilot,settings,mode:'update'});
    currentSource=false;socket.reply(sent.id,resultSummary);
    expect(await stale).toMatchObject({code:'stale_connection'});
    expect(socket.sent.filter(x=>x.method==='agent_summary')).toHaveLength(1);
    expect(()=>f.c.readConversationSummary(pane,{kind:'copilot',session_id:'invalid'},current)).toThrow();
  });

  it('unwatches a held source immediately but never uses the replacement socket', async () => {
    const f = fixture(true);
    await f.ready();
    const old = f.sockets[0]!, originalSocket = f.c.summaryConnection();
    const frame = hold(old, 'agent_conversation_source_watch', 'agent_conversation_source_unwatch');
    let visible = true;
    const reading = f.c.watchSummarySource(pane, C, () => visible).catch(error => error);
    await tick();
    visible = false;
    const withdraw = f.c.unwatchSummarySource(C, originalSocket);
    await tick();
    expect(frame('agent_conversation_source_unwatch').params).toEqual({ subscription_id: C });
    old.frame({ id: frame('agent_conversation_source_watch').id, error: { code: 'agent_cancelled' } });
    old.reply(frame('agent_conversation_source_unwatch').id, { removed: true });
    await expect(withdraw).resolves.toBeUndefined();
    expect(await reading).toMatchObject({ code: 'stale_connection' });
    old.drop();
    await tick();
    const fresh = f.sockets[1]!;
    fresh.frame({ event: 'welcome', connection_id: R });
    await tick();
    await expect(f.c.unwatchSummarySource(C, originalSocket)).rejects.toMatchObject({ code: 'stale_connection' });
    expect(fresh.sent.some(row => row.method === 'agent_conversation_source_unwatch')).toBe(false);
  });

  it('allows input and heartbeat while generating, then cancels at 150s without replacing an answered socket', async () => {
    vi.useFakeTimers();
    const f = fixture();
    await f.selected();
    const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_summary', 'agent_summary_cancel');
    const timeout = vi.fn();
    const result = f.c.generateConversationSummary(pane, source, settings, 'rebuild',
      current, new AbortController().signal, timeout).catch(error => error);
    await tick();
    const generation = frame('agent_summary');
    expect(generation.params).toEqual({ ...pane, ...source, settings, mode: 'rebuild' });
    f.c.input(P, Uint8Array.from([65]));
    await tick();
    expect(frame('pane_input').params).toMatchObject({ pane_id: P, run_id: R });
    await vi.advanceTimersByTimeAsync(149_999);
    expect(frame('ping')).toBeDefined();
    expect(timeout).not.toHaveBeenCalled();
    expect(frame('agent_summary_cancel')).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(timeout).toHaveBeenCalledTimes(1);
    const cancel = frame('agent_summary_cancel');
    expect(cancel.params).toEqual({ request_id: generation.id });
    socket.reply(cancel.id, { cancelled: true });
    socket.frame({ id: generation.id, error: { code: 'agent_cancelled' } });
    expect(await result).toMatchObject({ code: 'summary_timeout' });
    await vi.advanceTimersByTimeAsync(5001);
    expect(socket.closed).toBe(false);
    expect(socket.sent.filter(row => row.method === 'agent_summary')).toHaveLength(1);
  });

  it('closes at 155s only when the original reply never arrives and never replays generation', async () => {
    vi.useFakeTimers();
    const f = fixture(true);
    await f.ready();
    const old = f.sockets[0]!;
    const frame = hold(old, 'agent_summary', 'agent_summary_cancel');
    const timeout = vi.fn();
    const result = f.c.generateConversationSummary(pane, source, settings, 'update',
      current, new AbortController().signal, timeout).catch(error => error);
    await tick();
    await vi.advanceTimersByTimeAsync(150_000);
    const cancel = frame('agent_summary_cancel');
    expect(cancel.params).toEqual({ request_id: frame('agent_summary').id });
    old.reply(cancel.id, { cancelled: true });
    await vi.advanceTimersByTimeAsync(4999);
    expect(old.closed).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(await result).toMatchObject({ code: 'summary_timeout' });
    expect(old.closed).toBe(true);
    await tick();
    const next = f.sockets[1]!;
    next.frame({ event: 'welcome', connection_id: R });
    await tick();
    expect(next.sent.some(row => row.method.startsWith('agent_summary'))).toBe(false);
    expect(timeout).toHaveBeenCalledTimes(1);
  });

  it.each([150_001, 155_001])('checks a reply delivered after %d monotonic milliseconds before callbacks run',
    async elapsed => {
      const f = fixture();
      await f.ready();
      const socket = f.sockets[0]!, frame = hold(socket, 'agent_summary');
      const clock = vi.spyOn(performance, 'now').mockReturnValue(10);
      try {
        const timeout = vi.fn();
        const result = f.c.generateConversationSummary(pane, source, settings, 'update',
          current, new AbortController().signal, timeout).catch(error => error);
        await tick();
        expect(frame('agent_summary')).toBeDefined();
        clock.mockReturnValue(10 + elapsed);
        socket.reply(frame('agent_summary').id, summary);
        expect(await result).toMatchObject({ code: 'summary_timeout' });
        expect(timeout).toHaveBeenCalledTimes(1);
        expect(socket.closed).toBe(elapsed > 155_000);
      } finally {
        clock.mockRestore();
      }
    });

  it('ignores a completed result after explicit abort and keeps the accepted socket', async () => {
    const f = fixture();
    await f.ready();
    const socket = f.sockets[0]!;
    const frame = hold(socket, 'agent_summary', 'agent_summary_cancel');
    const abort = new AbortController();
    const result = f.c.generateConversationSummary(pane, source, settings, 'update',
      current, abort.signal, () => {}).catch(error => error);
    await tick();
    const generation = frame('agent_summary');
    abort.abort();
    await tick();
    const cancel = frame('agent_summary_cancel');
    expect(cancel.params).toEqual({ request_id: generation.id });
    socket.reply(generation.id, summary);
    socket.reply(cancel.id, { cancelled: false });
    expect(await result).toMatchObject({ code: 'agent_cancelled' });
    expect(socket.closed).toBe(false);
  });
});

const savedFile = '/private/soda state/dropped-files/soda-drop-44444444-4444-4444-8444-444444444444/資 料.txt';
const fileURL = '/dropped-file';
const fileBytes = (socket: FakeSocket) => socket.sent.filter(command => command.method === 'pane_input')
  .map(command => Buffer.from(String(command.params?.data_base64), 'base64url').toString());
function dropped(file = new File(['one'], '資料.txt'), scope = new AbortController()) {
  return { files: [file], scope: scope.signal, beganAt: performance.now(), run: R, modes: () => header().input };
}

it('puts one File after preceding keys and directly before subsequent keys in the native input queue', async () => {
  const f = fixture(); await f.selected();
  const socket = f.sockets[0]!;
  let finish!: (value: Response) => void;
  f.setHttp(path => path.endsWith(fileURL) ? new Promise(resolve => { finish = resolve; }) : Response.json({authenticated:true}));
  f.setInputReply(false);
  const finished=vi.fn(()=>{throw new Error('cleanup failure');});
  const request = {...dropped(),onFinished:finished};
  f.c.input(P, Uint8Array.of(76));
  f.c.inputDroppedFile(P, request);
  f.c.input(P, Uint8Array.of(82));
  await tick();
  expect(fileBytes(socket)).toEqual(['L']);
  expect(f.fetches.filter(x=>x.path.endsWith(fileURL))).toHaveLength(0);
  const left = socket.sent.find(command => command.method === 'pane_input')!;
  f.setInputReply(true); socket.reply(left.id, {accepted_bytes:1}); await tick();
  expect(fileBytes(socket)).toEqual(['L']);
  const [upload] = f.fetches.filter(x=>x.path.endsWith(fileURL));
  expect(upload!.path).toBe('/api/v1/panes/' + P + fileURL);
  expect(upload!.init?.body).toBe(request.files[0]);
  expect(upload!.init?.headers).toEqual({
    'Soda-Connection-Id': C, 'Soda-Run-Id': R, 'Soda-File-Length': '3',
    'Soda-File-Name': Buffer.from(request.files[0]!.name).toString('base64url'),
  });
  expect(upload!.init?.redirect).toBe('error');
  expect(() => f.c.inputDroppedFile(P, request)).toThrow(new OperationError('dropped_file_busy'));
  finish(Response.json({path:savedFile}, {status:201})); await tick(); await tick();
  expect(fileBytes(socket)).toEqual(['L', "'" + savedFile + "' ", 'R']);
  expect(finished).toHaveBeenCalledOnce();
});

it('allows an unselected terminal to reserve its FIFO position before selection settles', async () => {
  const f = fixture(); await f.selected();
  const socket = f.sockets[0]!;
  const request = dropped();
  let resolve!: (value: boolean) => void;
  const selected = new Promise<boolean>(done => { resolve = done; });
  f.setHttp(() => Response.json({path:savedFile}, {status:201}));
  f.c.inputDroppedFile(P, { ...request, selected });
  f.c.input(P, Uint8Array.of(107));
  await tick();
  expect(f.fetches.some(x=>x.path.endsWith(fileURL))).toBe(false);
  expect(fileBytes(socket)).toEqual([]);
  resolve(true); await tick(); await tick();
  expect(fileBytes(socket)).toEqual(["'" + savedFile + "' ", 'k']);
});

it('aborts expired uploads at the capture deadline, releasing same-owner keys without replay', async () => {
  vi.useFakeTimers({toFake: ['setTimeout', 'clearTimeout', 'performance']});
  const f = fixture(); await f.selected();
  const socket = f.sockets[0]!;
  let finish!: (value: Response) => void;
  f.setHttp(() => new Promise(resolve => { finish = resolve; }));
  f.c.inputDroppedFile(P, { ...dropped(), beganAt: performance.now() - 19_000 });
  f.c.input(P, Uint8Array.of(107));
  await tick();
  const request = f.fetches.find(x=>x.path.endsWith(fileURL))!;
  expect(request.init?.signal?.aborted).toBe(false);
  await vi.advanceTimersByTimeAsync(1000); await tick();
  expect(request.init?.signal?.aborted).toBe(true);
  expect(f.notices).toContain('dropped_file_timeout');
  expect(fileBytes(socket)).toEqual(['k']);
  finish(Response.json({path:savedFile}, {status:201})); await tick();
  expect(fileBytes(socket)).toEqual(['k']);
  expect(f.fetches.filter(x=>x.path.endsWith(fileURL))).toHaveLength(1);
});

it.each([false, true])('expires a rejected upload after its deadline before the timer callback (saved prefix %s)', async prefix => {
  let now = 100;
  const clock = vi.spyOn(performance, 'now').mockImplementation(() => now);
  try {
    const f = fixture(); await f.selected();
    const socket = f.sockets[0]!;
    let reject!: (error: Error) => void, count = 0;
    f.setHttp(() => ++count === 1 && prefix ? Response.json({path:savedFile}, {status:201}) : new Promise((_resolve, fail) => { reject = fail; }));
    const progress: string[] = [];
    const request = dropped();
    f.c.inputDroppedFile(P, { ...request, files: prefix ? [request.files[0]!, new File(['two'], 'two.txt')] : request.files,
      progress: state => progress.push(state) });
    f.c.input(P, Uint8Array.of(107));
    await tick(); await tick();
    expect(count).toBe(prefix ? 2 : 1);
    now += 20_000; // Advance the clock without running the scheduled timeout callback.
    reject(new Error('upload failed'));
    await tick(); await tick();
    expect(f.notices).toContain('dropped_file_timeout');
    expect(progress).toContain('timeout');
    expect(progress).not.toContain('partial');
    expect(progress).not.toContain('failed');
    expect(fileBytes(socket)).toEqual(['k']);
  } finally { clock.mockRestore(); }
});

it('retires a queued upload at its deadline even before preceding keys are acknowledged', async () => {
  vi.useFakeTimers({toFake: ['setTimeout', 'clearTimeout', 'performance']});
  const f = fixture(); await f.selected();
  const socket = f.sockets[0]!;
  f.setInputReply(false);
  f.c.input(P, Uint8Array.of(76));
  f.c.inputDroppedFile(P, { ...dropped(), beganAt: performance.now() - 19_000 });
  f.c.input(P, Uint8Array.of(82));
  await vi.advanceTimersByTimeAsync(1000);
  expect(f.notices).toContain('dropped_file_timeout');
  expect(f.fetches.some(x=>x.path.endsWith(fileURL))).toBe(false);
  expect(fileBytes(socket)).toEqual(['L']);
  const preceding = socket.sent.find(command => command.method === 'pane_input')!;
  f.setInputReply(true); socket.reply(preceding.id, {accepted_bytes:1}); await tick();
  expect(fileBytes(socket)).toEqual(['L', 'R']);
});

it('discards delayed upload and subsequent keys at a physical input owner change', async () => {
  const f = fixture(); await f.selected();
  const socket = f.sockets[0]!, original = new AbortController();
  let finish!: (value: Response) => void;
  f.setHttp(() => new Promise(resolve => { finish = resolve; }));
  f.c.inputDroppedFile(P, dropped(new File(['one'], '資料.txt'), original));
  f.c.input(P, Uint8Array.of(107));
  await tick();
  await f.c.view([P], null);
  await f.c.view([P], P);
  const request = f.fetches.find(x=>x.path.endsWith(fileURL))!;
  expect(request.init?.signal?.aborted).toBe(true);
  f.c.input(P, Uint8Array.of(110));
  finish(Response.json({path:savedFile}, {status:201})); await tick(); await tick();
  expect(fileBytes(socket)).toEqual(['n']);
  expect(f.notices).toContain('input_discarded');
});

it('never writes a malformed upload path or submits a file from a remote Client', async () => {
  const f = fixture(); await f.selected();
  f.setHttp(() => Response.json({path:'/unknown'}, {status:201}));
  f.c.inputDroppedFile(P, dropped()); f.c.input(P, Uint8Array.of(107)); await tick(); await tick();
  expect(fileBytes(f.sockets[0]!)).toEqual(['k']);
  expect(f.notices).toContain('outcome_unknown');

});

it('pins picker ownership to the physical connection and binding even when the run remains the same', async () => {
  const f=fixture(true);await f.selected();
  const owner=f.c.droppedFileOwner(P,R)!;
  expect(owner()).toBe(true);
  f.setBinding({});
  expect(owner()).toBe(false);
  const next=f.c.droppedFileOwner(P,R)!;
  expect(next()).toBe(true);
  f.sockets[0]!.drop();
  expect(next()).toBe(false);
});

it('cancels a local upload without a path and releases queued keys on the same run', async () => {
  const f=fixture(); await f.selected();
  let finish!: (value:Response)=>void;
  f.setHttp(()=>new Promise(resolve=>{finish=resolve;}));
  const cancel=new AbortController();f.c.inputDroppedFile(P,{...dropped(),cancel:cancel.signal});
  f.c.input(P,Uint8Array.of(107));await tick();cancel.abort();await tick();
  expect(fileBytes(f.sockets[0]!)).toEqual(['k']);
  finish(Response.json({path:savedFile},{status:201}));await tick();
  expect(fileBytes(f.sockets[0]!)).toEqual(['k']);
});

it('uploads a remote batch in order and inserts one quoted paste', async () => {
  const f = fixture(true); await f.selected();
  const socket = f.sockets[0]!, normal = socket.handler;
  socket.handler = command => {
    if (command.method === 'dropped_file_begin') queueMicrotask(() => socket.reply(command.id, { transfer_id: command.params!.transfer_id }));
    else if (command.method === 'dropped_file_chunk') queueMicrotask(() => socket.reply(command.id, { next_offset: Number(command.params!.offset) + Buffer.from(String(command.params!.data), 'base64').length }));
    else if (command.method === 'dropped_file_commit') queueMicrotask(() => socket.reply(command.id, {path:savedFile}));
    else normal(command);
  };
  f.c.inputDroppedFile(P, {...dropped(), files:[new File(['one'],'one'),new File(['two'],'two')]});
  await vi.waitFor(() => expect(fileBytes(socket)).toEqual(["'" + savedFile + "' '" + savedFile + "' "]));
  const requests = socket.sent.filter(c => c.method.startsWith('dropped_file_'));
  expect(requests.map(c => c.method)).toEqual(['dropped_file_begin','dropped_file_chunk','dropped_file_commit','dropped_file_begin','dropped_file_chunk','dropped_file_commit']);
  expect(requests.map(c => c.id)).toEqual([0x80000001,0x80000002,0x80000003,0x80000004,0x80000005,0x80000006]);
  expect(f.fetches.some(x => x.path.endsWith(fileURL))).toBe(false);
});

it('bounds remote chunks to four until acknowledgements arrive', async () => {
  const f=fixture(true); await f.selected();
  const socket=f.sockets[0]!, normal=socket.handler;
  socket.handler = command => {
    if (command.method==='dropped_file_begin') queueMicrotask(()=>socket.reply(command.id,{transfer_id:command.params!.transfer_id}));
    else if (!command.method.startsWith('dropped_file_')) normal(command);
  };
  const cancel=new AbortController();
  f.c.inputDroppedFile(P,{...dropped(),files:[new File([new Uint8Array(5*256*1024)],'large')],cancel:cancel.signal});
  await vi.waitFor(()=>expect(socket.sent.filter(c=>c.method==='dropped_file_chunk')).toHaveLength(4));
  const chunks=socket.sent.filter(c=>c.method==='dropped_file_chunk');
  expect(chunks.map(c=>c.params!.offset)).toEqual([0,262144,524288,786432]);
  socket.reply(chunks[0]!.id,{next_offset:262144});
  await vi.waitFor(()=>expect(socket.sent.filter(c=>c.method==='dropped_file_chunk')).toHaveLength(5));
  cancel.abort();await tick();
});

it('cancels before remote begin ACK, retires its late reply, and releases same-run input', async () => {
  const f=fixture(true); await f.selected();
  const socket=f.sockets[0]!, normal=socket.handler;
  socket.handler = command => { if (!command.method.startsWith('dropped_file_')) normal(command); };
  const cancel=new AbortController();
  f.c.inputDroppedFile(P,{...dropped(),cancel:cancel.signal}); f.c.input(P,Uint8Array.of(107));
  await tick(); const begin=socket.sent.find(c=>c.method==='dropped_file_begin')!;
  cancel.abort(); await tick();
  const cancelRequest=socket.sent.find(c=>c.method==='dropped_file_cancel')!;
  expect(cancelRequest.params?.transfer_id).toBe(begin.params?.transfer_id);
  socket.reply(begin.id,{transfer_id:begin.params?.transfer_id}); socket.reply(cancelRequest.id,{});
  await tick(); expect(fileBytes(socket)).toEqual(['k']);expect(socket.closed).toBe(false);
  expect(socket.sent.some(c=>c.method==='dropped_file_commit')).toBe(false);
});

function limitReached(subscription: string, link = P, limit = 1) {
  return { event: 'graph_limit_reached', subscription_id: subscription, link_id: link, limit };
}

function holdLimitWatch(socket: FakeSocket): Sent[] {
  const requests: Sent[] = [], original = socket.handler;
  socket.handler = command => {
    if (command.method === 'graph_limit_watch') requests.push(command);
    else original(command);
  };
  return requests;
}

it('registers limits exactly once in either readiness order on the already open ordinary socket', async () => {
  for (const early of [true, false]) {
    const f = fixture();
    const notice = f.hooks.graphLimit = vi.fn();
    if (early) {
      f.c.enableGraphLimitNotices();
      expect(f.sockets).toHaveLength(0);
      await f.c.start();
    } else {
      await f.ready();
    }
    const socket = f.sockets[0]!, watches = holdLimitWatch(socket);
    if (early) socket.frame({ event: 'welcome', connection_id: C });
    f.c.enableGraphLimitNotices();
    await tick();
    expect(watches).toHaveLength(1);
    expect(watches[0]!.params).toBeUndefined();
    f.c.enableGraphLimitNotices();
    socket.frame(limitReached(R));
    await tick();
    expect(watches).toHaveLength(1);
    expect(notice).not.toHaveBeenCalled();
    socket.reply(watches[0]!.id, { subscription_id: R });
    socket.frame(limitReached(R));
    await tick();
    expect(notice).toHaveBeenCalledExactlyOnceWith(C, { link: P, limit: 1 });
    expect(f.sockets).toHaveLength(1);
  }

  const remote = fixture(true);
  remote.hooks.graphLimit = vi.fn();
  remote.c.enableGraphLimitNotices();
  await remote.ready();
  remote.c.enableGraphLimitNotices();
  await tick();
  expect(remote.sockets[0]!.sent.some(row => row.method.startsWith('graph_limit_'))).toBe(false);
});

it('only adopts valid notices for the current registration and physical socket', async () => {
  const f = fixture();
  const notice = f.hooks.graphLimit = vi.fn();
  const retired = f.hooks.graphLimitRetired = vi.fn();
  await f.selected();
  const first = f.sockets[0]!, watches = holdLimitWatch(first);
  f.c.enableGraphLimitNotices();
  await tick();
  first.reply(watches[0]!.id, { subscription_id: R });
  first.frame(limitReached(T));
  first.frame({ ...limitReached(R), extra: true });
  first.frame(limitReached(R, 'invalid'));
  first.frame(limitReached(R, P, 101));
  first.frame(limitReached(R, P, 0));
  first.onmessage?.(new MessageEvent('message', {
    data: JSON.stringify(limitReached(R)).padEnd(513, ' '),
  }));
  await tick();
  expect(notice).not.toHaveBeenCalled();
  await f.c.refreshState();
  f.c.input(P, Uint8Array.of(65));
  await tick();
  expect(first.sent.find(row => row.method === 'pane_input')?.params?.data_base64).toBe('QQ');

  first.frame(limitReached(R));
  first.frame({ event: 'graph_limit_gap', subscription_id: T });
  first.frame({ event: 'graph_limit_gap', subscription_id: R });
  first.frame(limitReached(R));
  first.frame({ event: 'graph_limit_gap', subscription_id: R });
  await tick();
  expect(notice).toHaveBeenCalledExactlyOnceWith(C, { link: P, limit: 1 });
  expect(watches).toHaveLength(2);
  first.reply(watches[1]!.id, { subscription_id: T });
  first.frame(limitReached(R));
  first.frame(limitReached(T, P, 100));
  await tick();
  expect(notice.mock.calls).toEqual([[C, { link: P, limit: 1 }], [C, { link: P, limit: 100 }]]);

  await f.c.start();
  const second = f.sockets[1]!, fresh = holdLimitWatch(second);
  second.frame({ event: 'welcome', connection_id: W });
  first.frame(limitReached(T));
  await tick();
  expect(retired).toHaveBeenCalledExactlyOnceWith(C);
  expect(fresh).toHaveLength(1);
  second.reply(fresh[0]!.id, { subscription_id: R });
  second.frame(limitReached(T));
  second.frame(limitReached(R, P, 2));
  await tick();
  expect(notice.mock.calls).toEqual([
    [C, { link: P, limit: 1 }], [C, { link: P, limit: 100 }], [W, { link: P, limit: 2 }],
  ]);
  expect(f.c.phase).toBe('ready');
});

it('keeps ordinary input and reads alive while an optional graph limit registration expires or is unavailable', async () => {
  vi.useFakeTimers();
  for (const failure of ['deadline', 'unavailable', 'invalid receipt']) {
    const f = fixture();
    const notice = f.hooks.graphLimit = vi.fn();
    await f.selected();
    const socket = f.sockets[0]!, watches = holdLimitWatch(socket);
    f.c.enableGraphLimitNotices();
    await tick();
    expect(watches).toHaveLength(1);
    await f.c.refreshState();
    f.c.input(P, Uint8Array.of(66));
    await tick();
    expect(socket.sent.find(row => row.method === 'pane_input')?.params?.data_base64).toBe('Qg');
    if (failure === 'unavailable') socket.frame({ id: watches[0]!.id, error: { code: 'unavailable' } });
    else if (failure === 'invalid receipt') socket.reply(watches[0]!.id, { subscription_id: R, extra: true });
    else {
      await vi.advanceTimersByTimeAsync(5001);
      expect(f.c.phase).toBe('ready');
      socket.reply(watches[0]!.id, { subscription_id: R });
    }
    socket.frame(limitReached(R));
    await tick();
    f.c.enableGraphLimitNotices();
    await f.c.refreshState();
    f.c.input(P, Uint8Array.of(67));
    await tick();
    expect(socket.sent.filter(row => row.method === 'pane_input').at(-1)?.params?.data_base64).toBe('Qw');
    expect(f.c.phase).toBe('ready');
    expect(socket.closed).toBe(false);
    expect(f.sockets).toHaveLength(1);
    expect(watches).toHaveLength(1);
    expect(notice).not.toHaveBeenCalled();
  }
});

it('serializes arrangement, settings and history on the one available graph reply slot', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, original = socket.handler;
  const pending: Sent[] = [];
  socket.handler = command => command.method.startsWith('graph_') ? pending.push(command) : original(command);
  const location = {
    ...graphFixture(), revision: 7,
    positions: [{ pane_id: P, x: 40.125, y: 60.875 }],
    frames: [{ workspace_id: W, x: 20.125, y: 20.875, width: 320, height: 140 }],
    worktree_frames: [],
    unplaced: [],
  };
  let live = true;
  const loaded = f.c.localGraphArrangement(() => true);
  const history = f.c.graphLinkHistory(P, () => live).catch(error => error);
  const settings = f.c.graphLinkSettings(() => true);
  await tick();
  expect(pending.map(request => request.method)).toEqual(['graph_arrangement_get']);
  live = false;
  socket.reply(pending[0]!.id, location);
  expect((await loaded).positions.get(P)).toEqual(location.positions[0]);
  await expect(history).resolves.toMatchObject({ code: 'stale_connection' });
  await tick();
  expect(pending.map(request => request.method)).toEqual(['graph_arrangement_get', 'graph_links_get']);
  socket.reply(pending[1]!.id, { revision: 7, links: [], paused: false });
  await expect(settings).resolves.toMatchObject({ revision: 7 });
});

it('refreshes a visible graph target whose cached status was stopped before selecting it', async () => {
  const f=fixture();
  f.setStatus({pane_id:P,run_id:null,status:'not_running',pid:null,exit:null,terminal:null,error:null});
  await f.selected();
  expect(f.sockets[0]!.sent.filter(row=>row.method==='pane_subscribe')).toHaveLength(0);
  f.setStatus({pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null});
  await f.c.refreshGraphPaneStatus(P,()=>true);
  expect(f.fetches.filter(row=>row.path===`/api/v1/panes/${P}/status`)).toHaveLength(2);
  expect(f.sockets[0]!.sent.filter(row=>row.method==='pane_subscribe').at(-1)?.params).toMatchObject({pane_id:P,run_id:R});
});

it('does not refresh a graph target after its selection scope is invalidated', async () => {
  const f=fixture(); await f.selected();
  const before=f.fetches.length;
  await expect(f.c.refreshGraphPaneStatus(P,()=>false)).rejects.toMatchObject({code:'stale_connection'});
  expect(f.fetches).toHaveLength(before);
});

it('cancels a queued graph pane add before send and marks an actual send attempt', async () => {
  const f=fixture(); await f.ready();
  const socket=f.sockets[0]!, original=socket.handler, pending:Sent[]=[];
  socket.handler=command=>command.method.startsWith('graph_')?pending.push(command):original(command);
  const options=f.c.graphPaneOptions(W,T,()=>true);
  const request={boot_id:C,operation_id:R,workspace_id:W,tab_id:T,anchor_pane_id:P,target_stamp:'a'.repeat(64),name:'p',kind:'shell' as const,agent_name:null,supervisor:null};
  let live=true, attempts=0;
  const cancelled=f.c.graphPaneAdd(request,()=>live,()=>attempts++).catch(error=>error);
  await tick(); live=false;
  socket.reply(pending[0]!.id,{boot_id:C,operation_id:R,anchor_pane_id:P,target_stamp:'a'.repeat(64),engines:[]});
  await options; await expect(cancelled).resolves.toMatchObject({code:'stale_connection'});
  expect(attempts).toBe(0);
  const next=f.c.graphPaneAdd(request,()=>true,()=>attempts++);
  await tick(); expect(attempts).toBe(1);
  socket.reply(pending[1]!.id,{boot_id:C,operation_id:R,attempt:1,phase:'creating',location:null,reason:null,name_result:null});
  await expect(next).resolves.toMatchObject({phase:'creating'});
});

it('checks fork origin revision, endpoint pairs and the response limit', () => {
  const pair = { source_pane_id: P, child_pane_id: R };
  const valid = { revision: 2, origins: [pair, { source_pane_id: P, child_pane_id: T }] };
  expect(graphForkOrigins(valid)).toEqual(valid);
  for (const invalid of [
    { ...valid, revision: -1 },
    { ...valid, revision: Number.MAX_SAFE_INTEGER + 1 },
    { ...valid, origins: [{ ...pair, child_pane_id: P }] },
    { ...valid, origins: [pair, { ...pair, source_pane_id: T }] },
    { ...valid, origins: [{ ...pair, source_pane_id: '00000000-0000-0000-0000-000000000000' }] },
    { ...valid, origins: [{ ...pair, delivery: true }] },
    { ...valid, origins: Array.from({ length: 513 }, () => pair) },
  ]) expect(() => graphForkOrigins(invalid)).toThrow(ProtocolError);
});

it('keeps the graph reply slot and lets ordinary connection controls proceed around a failed origin read', async () => {
  vi.useFakeTimers();
  const f = fixture();
  await f.selected();
  const socket = f.sockets[0]!, original = socket.handler;
  const pending: Sent[] = [];
  socket.handler = command => command.method.startsWith('graph_') ? pending.push(command) : original(command);

  const origins = f.c.localGraphForkOrigins(() => true).catch(error => error);
  const settings = f.c.graphLinkSettings(() => true);
  await tick();
  expect(pending.map(({ method, params }) => ({ method, params }))).toEqual([
    { method: 'graph_fork_origins_get', params: undefined },
  ]);
  await f.c.refreshState();
  f.c.input(P, Uint8Array.of(66));
  await tick();
  expect(socket.sent.find(row => row.method === 'pane_input')?.params?.data_base64).toBe('Qg');
  await vi.advanceTimersByTimeAsync(5001);
  await expect(origins).resolves.toMatchObject({ code: 'unavailable' });
  await tick();
  expect(pending.map(request => request.method)).toEqual(['graph_fork_origins_get', 'graph_links_get']);
  socket.reply(pending[0]!.id, { revision: 1, origins: [] });
  socket.reply(pending[1]!.id, { revision: 2, links: [], paused: false });
  await expect(settings).resolves.toMatchObject({ revision: 2 });

  const malformed = f.c.localGraphForkOrigins(() => true);
  await tick();
  socket.reply(pending[2]!.id, { revision: 1, origins: [{ source_pane_id: P, child_pane_id: P }] });
  await expect(malformed).rejects.toBeInstanceOf(ProtocolError);
  expect(f.c.phase).toBe('ready');
  expect(socket.closed).toBe(false);

  let current = true;
  const retired = f.c.localGraphForkOrigins(() => current);
  await tick();
  current = false;
  socket.reply(pending[3]!.id, { revision: 2, origins: [] });
  await expect(retired).rejects.toMatchObject({ code: 'stale_connection' });
  const remote = fixture(true);
  await remote.ready();
  await expect(remote.c.localGraphForkOrigins(() => true)).rejects.toMatchObject({ code: 'stale_connection' });
  expect(remote.sockets[0]!.sent.some(request => request.method === 'graph_fork_origins_get')).toBe(false);
});

it('requires every current pane to be placed or explicitly unplaced and bounds its frame', () => {
  const placement = {
    ...graphFixture(), revision: 7,
    positions: [{ pane_id: P, x: 999_999.875, y: -999_999.75 }],
    frames: [{ workspace_id: W, x: 999_979.875, y: -1_000_039.75, width: 320, height: 140 }],
    worktree_frames: [],
    unplaced: [],
  };
  const parsed = graphArrangement(placement);
  expect(parsed.positions.get(P)).toEqual(placement.positions[0]);
  expect(parsed.frames.get(W)).toEqual(placement.frames[0]);
  expect(parsed.revision).toBe(7);
  expect(graphArrangement({ ...placement, positions: [], frames: [], unplaced: [P] }).unplaced.has(P)).toBe(true);
  for (const corrupted of [
    { ...placement, unplaced: [P] },
    { ...placement, positions: [] },
    { ...placement, frames: [] },
    { ...placement, positions: [...placement.positions, ...placement.positions] },
    { ...placement, positions: [{ ...placement.positions[0], y: -1_000_000.125 }] },
    { ...placement, frames: [{ ...placement.frames[0], workspace_id: T }] },
    { ...placement, frames: [{ ...placement.frames[0], width: 1 }] },
    { ...placement, frames: [{ ...placement.frames[0], height: Infinity }] },
    { ...placement, revision: Number.MAX_SAFE_INTEGER + 1 },
  ]) {
    expect(() => graphArrangement(corrupted)).toThrow(ProtocolError);
  }
});

it('accepts a worktree with a positioned member and rejects inconsistent outer frames', () => {
  const original = graphFixture().workspaces[0]!;
  const secondWorkspace = 'fdfa3374-283d-40da-8d4f-a2ac23a69919';
  const secondTab = '030420c7-e8a2-4db8-8358-b637386a1c49';
  const secondPane = '3dd971a1-f7fc-4891-bb4d-ed16e2c232e5';
  const parent = { key: 'a'.repeat(43), workspace_ids: [secondWorkspace, W], x: 0, y: -20, width: 360, height: 200 };
  const wire = {
    workspaces: [original, {
      ...original, workspace_id: secondWorkspace,
      tabs: [{ ...original.tabs[0], tab_id: secondTab, panes: [{ ...original.tabs[0]!.panes[0], pane_id: secondPane }] }],
    }],
    revision: 7, positions: [{ pane_id: P, x: 40, y: 60 }],
    frames: [{ workspace_id: W, x: 20, y: 20, width: 320, height: 140 }],
    worktree_frames: [parent], unplaced: [secondPane],
  };
  expect(graphArrangement(wire).worktreeFrames).toEqual([parent]);
  expect(graphArrangement(wire).unplaced.has(secondPane)).toBe(true);
  for (const worktree_frames of [
    [{ ...parent, key: '/private/.git' }],
    [{ ...parent, workspace_ids: [W] }],
    [{ ...parent, workspace_ids: [W, T] }],
    [{ ...parent, workspace_ids: [W, W] }],
    [{ ...parent, width: 338 }],
    [{ ...parent, height: Infinity }],
    [parent, { ...parent, key: 'b'.repeat(43) }],
    [parent, parent],
  ]) {
    expect(() => graphArrangement({ ...wire, worktree_frames })).toThrow(ProtocolError);
  }
  expect(() => graphArrangement({ ...wire, frames: [], positions: [], unplaced: [P, secondPane] })).toThrow(ProtocolError);
});

it('keeps a retired watch denial quiet and reports the current management denial explicitly', async () => {
  const f = fixture();
  await f.ready();
  const socket = f.sockets[0]!, pending = holdGraphSubscriptions(socket);
  const old = vi.fn(), current = vi.fn();
  const stop = f.c.watchGraphRuns(() => true, old);
  await tick();
  stop();
  f.c.watchGraphRuns(() => true, current);
  socket.frame({ id: pending[0]!.id, error: { code: 'authentication_required' } });
  await tick();
  expect(old).not.toHaveBeenCalled();
  expect(pending.map(job => job.method)).toEqual(['graph_history_watch', 'graph_history_watch']);
  socket.frame({ id: pending[1]!.id, error: { code: 'authentication_required' } });
  await tick();
  expect(current).toHaveBeenCalledExactlyOnceWith({ kind: 'authentication_required' });
  expect(f.c.phase).toBe('ready');
});

it('session history rejects stale sends and never retries a resume after connection loss', async () => {
  const f = fixture(); await f.ready();
  const socket = f.sockets[0]!, normal = socket.handler, requests: Sent[] = [];
  socket.handler = req => req.method.startsWith('agent_') ? requests.push(req) : normal(req);
  const current = f.c.localManagementConnection();
  const list = f.c.agentSessions({query: '\u0001'.repeat(200)}, current);
  await tick();
  expect(requests[0]!.method).toBe('agent_sessions');
  const session = {kind:'codex' as const, session_id:'thread_1', title:'hello', cwd:null, updated_at:1};
  socket.reply(requests[0]!.id, {sessions:[session], partial:true});
  expect(await list).toEqual({sessions:[session], partial:true});
  const sent = vi.fn();
  await expect(f.c.agentResume(forkSource, session, () => false, current, sent)).rejects.toMatchObject({code:'stale_connection'});
  expect(requests).toHaveLength(1);
  const resume = f.c.agentResume(forkSource, session, current, current, sent);
  await tick();
  expect(requests[1]).toMatchObject({method:'agent_resume', params:{...forkSource,kind:'codex',session_id:'thread_1'}});
  expect(sent).toHaveBeenCalledOnce();
  socket.drop();
  await expect(resume).rejects.toMatchObject({code:'outcome_unknown'});
  expect(requests.filter(request => request.method === 'agent_resume')).toHaveLength(1);
});

it('prepares an exact notice run without moving input, and retires it when confirmation becomes stale', async () => {
  const f = fixture(); await f.ready(); const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const original = socket.handler, confirms: Sent[] = [];
  socket.handler = request => request.method === 'notification_confirm_open' ? confirms.push(request) : original(request);
  let current = true, provisional = 0;
  const lease = await f.c.prepareNotification(notice, () => current, async () => { provisional++; return true; });
  expect(provisional).toBe(1);
  expect(f.c.status?.pane_id).toBe(P);
  f.c.input(P, new Uint8Array([65]));
  expect(() => f.c.input(Q, new Uint8Array([66]))).toThrow(OperationError);
  const confirmation = f.c.confirmNotification(notice, () => current).catch(error => error);
  await tick(); expect(confirms).toHaveLength(1);
  current = false;
  socket.reply(confirms[0]!.id, { notice: { notice_id: C, kind: 'waiting' } });
  expect(await confirmation).toMatchObject({ code: 'stale_connection' });
  expect(lease.promote()).toBe(false); lease.release(); await tick();
  expect(f.c.status?.pane_id).toBe(P);
  expect(socket.sent.filter(item => item.method === 'pane_input').map(item => item.params?.pane_id)).toEqual([P]);
});

it('hands a confirmed provisional paint to the selected pane before allowing input', async () => {
  const f = fixture(); await f.ready(); const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const original = socket.handler;
  socket.handler = request => request.method === 'notification_confirm_open'
    ? queueMicrotask(() => socket.reply(request.id, { notice: { notice_id: C, kind: 'waiting' } })) : original(request);
  const lease = await f.c.prepareNotification(notice, () => true, async () => true);
  expect(await f.c.confirmNotification(notice, () => true)).toBe(true);
  expect(lease.promote()).toBe(true);
  await f.c.view([Q], Q);
  f.c.input(Q, new Uint8Array([66])); await tick();
  expect(socket.sent.filter(item => item.method === 'pane_input').at(-1)?.params?.pane_id).toBe(Q);
  lease.release();
});

it('repaints the latest provisional delta before the selected run may receive input', async () => {
  const f = fixture(); await f.ready(); const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const rendered: string[] = []; let finishPaint!: () => void, visibleGuard!: () => boolean;
  const stageGuards: (() => boolean)[] = [];
  f.hooks.render = async (snapshot, current) => {
    rendered.push(snapshot.header.sequence);
    if (rendered.length === 1) visibleGuard = current;
    expect(current()).toBe(true);
    if (rendered.length === 1) await new Promise<void>(resolve => { finishPaint = resolve; });
    return current();
  };
  const stage = vi.fn(async (_snapshot, current: () => boolean) => {
    expect(current()).toBe(true); stageGuards.push(current); return true;
  });
  const lease = await f.c.prepareNotification(notice, () => true, stage);
  expect(lease.promote()).toBe(true);
  const switching = f.c.view([Q], Q);
  await vi.waitFor(() => expect(rendered).toEqual(['1']));
  socket.frame({ ...header('2','1'), pane_id: Q });
  socket.frame({ ...rows([], '2'), pane_id: Q });
  socket.frame({ ...commit('2'), pane_id: Q });
  await vi.waitFor(() => expect(stage).toHaveBeenCalledTimes(2));
  expect(visibleGuard()).toBe(false);
  expect(stageGuards).toHaveLength(2);
  expect(stageGuards[1]!()).toBe(false);
  expect(() => f.c.input(Q, new Uint8Array([66]))).toThrow(OperationError);
  finishPaint(); await switching;
  expect(rendered).toEqual(['1','2']);
  f.c.input(Q, new Uint8Array([66])); await tick();
  expect(socket.sent.filter(item => item.method === 'pane_input').at(-1)?.params?.pane_id).toBe(Q);
  lease.release();
});

describe('current Git transport',()=>{
 it('checks the captured connection before and after pane status, retaining the local default',async()=>{
  const local=fixture();await local.ready();
  expect(await local.c.currentPaneStatus(P,R,'running',()=>true)).toBe(true);
  const remote=fixture(true);await remote.ready();const connection=remote.c.summaryConnection();
  expect(await remote.c.currentPaneStatus(P,R,'running',()=>true)).toBe(false);
  expect(await remote.c.currentPaneStatus(P,R,'running',()=>true,undefined,connection)).toBe(true);
  let finish!:(response:Response)=>void;remote.setHttp(()=>new Promise(resolve=>{finish=resolve;}));
  let current=true;const pending=remote.c.currentPaneStatus(P,R,'running',()=>true,undefined,()=>current&&connection());await tick();
  current=false;finish(Response.json({pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null}));
  expect(await pending).toBe(false);
  remote.setBinding({});
  const count=remote.fetches.length;
  expect(await remote.c.currentPaneStatus(P,R,'running',()=>true,undefined,connection)).toBe(false);
  expect(remote.fetches).toHaveLength(count);
 });
 it('sends authenticated read requests and rejects retired generations and cancellation',async()=>{
  const f=fixture();await f.ready();const oid='a'.repeat(40),base={version:1,workspace_id:W};
  f.setHttp(path=>Response.json(path.endsWith('git-history')?{...base,status:'history',commits:[],truncated:false}:path.endsWith('git-graph')?{...base,status:'graph',text:'* '+oid+' test\n',truncated:false}:path.endsWith('git-status')?{...base,status:'changes',files:[]}:path.endsWith('git-commit-diff')?{...base,commit_id:oid,status:'diff',patch:''}:{...base,mode:'unstaged',status:'untracked',patch:'hello'}));
  await f.c.gitHistory(W);expect(await f.c.gitGraph(W)).toEqual({status:'graph',text:'* '+oid+' test\n',truncated:false});await f.c.gitChanges(W);await f.c.gitCommitDiff(W,oid,null);await f.c.gitWorktreeDiff(W,'unstaged','file');
  const requests=f.fetches.filter(r=>r.path.includes('/git-'));expect(requests).toHaveLength(5);expect(requests.some(r=>r.path==='/api/v1/files/git-graph')).toBe(true);for(const r of requests)expect(r.init).toMatchObject({method:'POST',credentials:'same-origin',cache:'no-store'});
  f.setHttp(()=>Response.json({...base,workspace_id:'1452ef55-ed70-4f22-9fd7-0c2b457f8f2e',status:'graph',text:'',truncated:false}));await expect(f.c.gitGraph(W)).rejects.toThrow();
  let finish!:(r:Response)=>void;f.setHttp(()=>new Promise(resolve=>{finish=resolve;}));const pending=f.c.gitHistory(W);const observed=expect(pending).rejects.toEqual(new OperationError('stale_connection'));await tick();f.c.dispose();finish(Response.json({...base,status:'history',commits:[],truncated:false}));await observed;
  for(const kind of ['history','graph'] as const){const next=fixture();await next.ready();let cancel!:()=>void,aborted=false;const cancellation=new Promise<void>(r=>{cancel=r;});next.setHttp((_path,init)=>new Promise((_resolve,reject)=>{init!.signal!.addEventListener('abort',()=>{aborted=true;reject(new DOMException('cancelled','AbortError'));});}));const reading=kind==='history'?next.c.gitHistory(W,cancellation):next.c.gitGraph(W,cancellation);const rejected=expect(reading).rejects.toEqual(new OperationError('unavailable'));await tick();cancel();await rejected;expect(aborted).toBe(true);}
 });
});

it('keeps original URI resolution inside the input FIFO and does not apply the copy limit', async () => {
  const f=fixture(); await f.selected(); const socket=f.sockets[0]!;
  const big=new File(['x'],'large.txt'); Object.defineProperty(big,'size',{value:257*1024*1024});
  const revision='a'.repeat(64); let resolveReply!: (value:Response)=>void;
  f.setHttp((path,init)=>{
    if(path.endsWith('/terminal-files/resolve')) { expect(JSON.parse(String(init?.body)).files).toEqual([{name:'large.txt',size:257*1024*1024}]); return new Promise(done=>{resolveReply=done;}); }
    if(path.endsWith('/terminal-files/info')) throw new Error('manual local must not query info');
    throw new Error('unexpected copy');
  });
  f.c.input(P,Uint8Array.of(76));
  f.c.inputDroppedFile(P,{...dropped(big),fileUris:['file:///tmp/large.txt'],locality:'local'});
  f.c.input(P,Uint8Array.of(82)); await tick();
  expect(fileBytes(socket)).toEqual(['L']);
  resolveReply(Response.json({results:[{kind:'file',path:'/tmp/large.txt',revision,size:257*1024*1024}]}));
  await tick(); await tick();
  expect(fileBytes(socket)).toEqual(['L',"'/tmp/large.txt' ",'R']);
  expect(f.fetches.some(x=>x.path.endsWith(fileURL))).toBe(false);
});

it('copies all content after URI mismatch, but URI-only directories need no dummy File', async () => {
  const f=fixture(); await f.selected(); const socket=f.sockets[0]!;
  f.setHttp(path=>path.endsWith('/terminal-files/resolve') ? Response.json({error:{code:'drop_mismatch'}},{status:422}) :
    path.endsWith(fileURL) ? Response.json({path:savedFile},{status:201}) : Response.json({authenticated:true}));
  f.c.inputDroppedFile(P,{...dropped(),fileUris:['file:///tmp/not-matching'],locality:'local'}); await tick(); await tick();
  expect(fileBytes(socket)).toEqual(["'"+savedFile+"' "]);
  f.setHttp(path=>path.endsWith('/terminal-files/resolve') ? Response.json({results:[{kind:'directory',path:'/tmp/dir',revision:'b'.repeat(64)}]}) : Response.json({authenticated:true}));
  f.c.inputDroppedFile(P,{...dropped(),files:undefined,fileUris:['file:///tmp/dir'],locality:'local'}); await tick(); await tick();
  expect(fileBytes(socket)).toEqual(["'"+savedFile+"' ","'/tmp/dir' "]);
});

it('keeps a cancelled action on its original live connection after selection changes', async () => {
  const f=fixture(); await f.selected(); const port=f.c.terminalFiles(P,R)!;
  f.setHttp((path,init)=>{
    expect(path).toBe('/api/v1/terminal-files/cancel');
    expect((init?.headers as Record<string,string>)['soda-connection-id']).toBe(C);
    return Response.json({action_id:C,state:'cancelled',code:null,transport:null});
  });
  await f.c.view([],null); await tick();
  expect(port.current()).toBe(false);
  await expect(port.cancel(C)).resolves.toMatchObject({state:'cancelled'});
  await expect(port.status(C)).rejects.toMatchObject({code:'stale_connection'});
});

it('does not copy or paste after original-path resolution is cancelled', async () => {
  const f=fixture(); await f.selected(); const socket=f.sockets[0]!;
  let resolveReply!: (value:Response)=>void;
  f.setHttp(path=>path.endsWith('/terminal-files/resolve') ? new Promise(done=>{resolveReply=done;}) : Response.json({path:savedFile},{status:201}));
  const cancel=new AbortController();
  f.c.inputDroppedFile(P,{...dropped(),fileUris:['file:///tmp/file'],locality:'local',cancel:cancel.signal});
  await tick(); cancel.abort(); await tick();
  resolveReply(Response.json({results:[{kind:'file',path:'/tmp/file',revision:'a'.repeat(64),size:3}]}));
  await tick(); await tick();
  expect(fileBytes(socket)).toEqual([]);
  expect(f.fetches.some(x=>x.path.endsWith(fileURL))).toBe(false);
});

it('does not copy matched URI files when their quoted paths exceed the input limit', async () => {
  const f=fixture(); await f.selected(); const socket=f.sockets[0]!;
  const files=[new File(['1'],'one'),new File(['2'],'two'),new File(['3'],'three')];
  const directory='/'+Array(20).fill('a'.repeat(140)).join('/');
  const paths=files.map(file=>`${directory}/${file.name}`);
  expect(paths.reduce((n,path)=>n+new TextEncoder().encode(path).length,0)).toBeLessThan(12288);
  expect(paths.every(path=>path.split('/').every(part=>part.length<=255))).toBe(true);
  f.setHttp(path=>path.endsWith('/terminal-files/resolve') ? Response.json({results:paths.map(path=>({kind:'file',path,revision:'a'.repeat(64),size:1}))}) :
    path.endsWith(fileURL) ? Response.json({path:savedFile},{status:201}) : Response.json({authenticated:true}));
  f.c.inputDroppedFile(P,{...dropped(),files,fileUris:paths.map(path=>`file://${path}`),locality:'local'});
  await tick(); await tick();
  expect(f.fetches.filter(x=>x.path.endsWith(fileURL))).toHaveLength(0);
  expect(fileBytes(socket)).toEqual([]);
  expect(f.notices).toContain('input_limit');
});

it('binds a pending normal paint to the physical connection captured when the socket opened', async () => {
  const f = fixture(true); await f.ready();
  let guard!: () => boolean, finish!: (value: boolean) => void;
  f.hooks.render = (_snapshot, current) => { guard = current; return new Promise(resolve => { finish = resolve; }); };
  const selecting = f.c.view([P], P).catch(() => {}); await tick();
  expect(guard()).toBe(true);
  f.setBinding({}); expect(guard()).toBe(false);
  f.sockets[0]!.drop(); finish(false); await selecting; await tick();
  expect(guard()).toBe(false);
  expect(f.sockets[0]!.sent.some(frame => frame.method === 'pane_ack')).toBe(false);
});

it('expires provisional and handover paint guards after their invocation and release', async () => {
  const f = fixture(); await f.ready(); const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const guards: (() => boolean)[] = [];
  const lease = await f.c.prepareNotification(notice, () => true, async (_snapshot, current) => {
    expect(current()).toBe(true); guards.push(current); return true;
  });
  expect(guards[0]!()).toBe(false);
  expect(lease.promote()).toBe(true);
  let finish!: () => void;
  f.hooks.render = async (_snapshot, current) => {
    guards.push(current); expect(current()).toBe(true);
    await new Promise<void>(resolve => { finish = resolve; }); return current();
  };
  const switching = f.c.view([Q], Q); await vi.waitFor(() => expect(guards).toHaveLength(2));
  expect(guards[1]!()).toBe(true);
  const removed = f.c.view([], null); expect(guards[1]!()).toBe(false);
  finish(); await removed; await expect(switching).rejects.toMatchObject({ code: 'stale_connection' });
  expect(socket.sent.filter(frame => frame.method === 'pane_ack')).toHaveLength(2);
});

it('opts both visible and provisional subscriptions into inline images', async () => {
  const f = fixture(true); f.hooks.inlineImages = true; await f.ready();
  const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const lease = await f.c.prepareNotification({ workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' }, () => true, async (_s, current) => current());
  const subscriptions = socket.sent.filter(frame => frame.method === 'pane_subscribe');
  expect(subscriptions.map(frame => frame.params?.inline_images)).toEqual([true, true]);
  lease.release();
});

it('invalidates the handover paint when its deadline expires', async () => {
  const f = fixture(); await f.ready(); multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const lease = await f.c.prepareNotification({ workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' }, () => true, async () => true);
  expect(lease.promote()).toBe(true);
  vi.useFakeTimers(); let guard!: () => boolean;
  f.hooks.render = async (_s, current) => { guard = current; return await new Promise<boolean>(() => {}); };
  const switching = f.c.view([Q], Q).catch(error => error); await tick();
  expect(guard()).toBe(true);
  await vi.advanceTimersByTimeAsync(2501);
  expect(guard()).toBe(false);
  expect(await switching).toMatchObject({ code:'stale_connection' });
});

it('pane transfer binds the normal connection, classifies typed rejection and never trusts late apply', async()=>{
  const f=fixture();await f.ready();const connection=f.c.transferConnection();
  f.setHttp(()=>Response.json({status:'rejected',code:'target_changed'},{status:409}));
  await expect(f.c.transferHttp('move',{op:'begin'},connection,()=>true)).rejects.toMatchObject({code:'target_changed'});
  expect(f.fetches.at(-1)?.init?.headers).toMatchObject({'soda-connection-id':C});
  await expect(f.c.transferHttp('arrange',{op:'begin'},connection,()=>true)).rejects.toMatchObject({code:'target_changed'});
  expect(f.fetches.at(-1)?.path).toBe('/api/v1/terminal/arrange-pane');
  f.setHttp(()=>Response.json({status:'rejected',code:'protected'},{status:409}));
  await expect(f.c.transferHttp('arrange',{op:'begin'},connection,()=>true)).rejects.toMatchObject({code:'unavailable'});
  let resolve!: (response:Response)=>void;
  f.setHttp(()=>new Promise<Response>(done=>{resolve=done;}));
  const sent=f.c.transferHttp('move',{op:'apply'},connection,()=>true,true);
  f.sockets.at(-1)!.drop();resolve(Response.json({status:'ok',result:{op:'applied'}}));
  await expect(sent).rejects.toMatchObject({code:'outcome_unknown'});
  await expect(f.c.transferHttp('move',{op:'apply'},connection,()=>true,true)).rejects.toMatchObject({code:'stale_connection'});
});

it('reads current arrangement pane status only while its owner remains current', async()=>{
  const f=fixture();await f.ready();
  const status=await f.c.observeArrangementPaneStatus(P,()=>true);
  expect(status).toMatchObject({pane_id:P,run_id:R,status:'running'});
  expect(f.fetches.at(-1)?.path).toBe(`/api/v1/panes/${P}/status`);
  await expect(f.c.observeArrangementPaneStatus(P,()=>false)).rejects.toMatchObject({code:'stale_connection'});
});

it('pane transfer bounds replies and permits verify only with a current local connection', async()=>{
  const f=fixture();await f.ready();const connection=f.c.transferConnection();
  f.setHttp(()=>Response.json({screen:'x'.repeat(128*1024)}));
  await expect(f.c.transferHttp('screen',{},connection,()=>true)).rejects.toBeInstanceOf(ProtocolError);
  f.setHttp(()=>Response.json({status:'rejected',code:'target_changed',extra:true},{status:409}));
  await expect(f.c.transferHttp('move',{op:'apply'},connection,()=>true,true)).rejects.toMatchObject({code:'outcome_unknown'});
  f.setHttp(()=>Response.json({status:'ok',result:{op:'verified'}}));
  expect(await f.c.transferHttp('move',{op:'verify',expected:{}},connection,()=>true)).toEqual({op:'verified'});
  f.setHttp(()=>Response.json({authenticated:false}));
  await f.c.logout();
  await expect(f.c.transferHttp('move',{op:'verify',expected:{}},connection,()=>true)).rejects.toMatchObject({code:'stale_connection'});
});

it('checks local workspace organization availability and correlates acknowledgements', async()=>{
  const f=fixture();await f.ready();const connection=f.c.localManagementConnection();
  f.setHttp(()=>new Response(null,{status:204}));expect(await f.c.organizationAvailable(connection)).toBe(true);
  const request={op:'rename_workspace' as const,workspace_id:W,expected_label:'',expected_group_id:null,label:'new'};
  f.setHttp(()=>Response.json({status:'ok',op:request.op,result:'changed',target_id:W}));
  expect(await f.c.organize(request,connection)).toBe('changed');
  f.setHttp(()=>Response.json({status:'ok',op:request.op,result:'changed',target_id:T}));
  await expect(f.c.organize(request,connection)).rejects.toMatchObject({code:'outcome_unknown'});
  f.setHttp(()=>Response.json({status:'rejected',code:'save_failed'},{status:503}));
  await expect(f.c.organize(request,connection)).rejects.toMatchObject({code:'save_failed'});
  f.setHttp(()=>Response.json({status:'outcome_unknown'},{status:503}));
  await expect(f.c.organize(request,connection)).rejects.toMatchObject({code:'outcome_unknown'});
});

it('repaints a nonactive graph pane before treating its current run as usable', async () => {
  const f = fixture(); await f.ready();
  await f.c.view([P], null); await tick();
  const before = f.rendered.length;
  await expect(f.c.paintGraphPane(P, () => true)).resolves.toBe(R);
  expect(f.rendered.length).toBe(before + 1);
  expect(f.c.canResize(P, R)).toBe(true);
  expect(() => f.c.input(P, new Uint8Array([65]))).toThrow(OperationError);
});

it('retires a delayed graph repaint on close and never revives its input or ACK', async () => {
  const f = fixture(); await f.ready(); await f.c.view([P], null); await tick();
  const socket = f.sockets[0]!, acknowledgements = socket.sent.filter(item => item.method === 'pane_ack').length;
  let finish!: (value: boolean) => void, guard!: () => boolean, live = true;
  f.hooks.render = (_snapshot, current) => { guard = current; return new Promise(resolve => { finish = resolve; }); };
  const painting = f.c.paintGraphPane(P, () => live);
  await vi.waitFor(() => expect(finish).toBeTypeOf('function'));
  live = false;
  const closing = f.c.view([], null);
  await expect(painting).rejects.toMatchObject({ code: 'stale_connection' });
  finish(true); await closing; await tick();
  expect(guard()).toBe(false);
  expect(f.c.canResize(P, R)).toBe(false);
  expect(socket.sent.filter(item => item.method === 'pane_ack')).toHaveLength(acknowledgements);
});

it('correlates agent display events and sends the captured seen tuple', async () => {
  const f=fixture(), changed=vi.fn(); f.hooks.agentDisplayChanged=changed; await f.ready();
  const socket=f.sockets[0]!, normal=socket.handler;
  socket.handler=request=>{if(request.method!=='agent_display_watch'&&request.method!=='agent_display_seen')normal(request);};
  const pane={workspace_id:W,pane_id:P,run_id:R};
  const row={...pane,status:'observed',agent:{id:T,kind:'codex',state:'idle',since_ms:10,completion_seq:2,seen_seq:1},observed_at_ms:100,expires_at_ms:5100};
  const watch=f.c.watchAgentDisplay(C,[pane],()=>true);await tick();
  const request=socket.sent.findLast(x=>x.method==='agent_display_watch')!;
  socket.reply(request.id,{subscription_id:C,rows:[row]});await expect(watch).resolves.toEqual([row]);
  socket.frame({event:'agent_display_changed',subscription_id:C,rows:[row]});await tick();expect(changed).toHaveBeenCalledWith(C,[row]);
  const seen=f.c.seenAgentDisplay(pane,T,2,()=>true);await tick();
  const ack=socket.sent.findLast(x=>x.method==='agent_display_seen')!;
  expect(ack.params).toEqual({...pane,instance_id:T,completion_seq:2});socket.reply(ack.id,{seen:true});await expect(seen).resolves.toBeUndefined();
});

it('reads native usage for the exact run and fences a late reply after source invalidation', async () => {
  const f=fixture();await f.ready();const socket=f.sockets[0]!,normal=socket.handler;
  socket.handler=request=>{if(request.method!=='agent_usage')normal(request);};
  const target={workspace_id:W,pane_id:P,run_id:R};
  const value={version:1,...target,status:'recorded',partial:false,usage:{engine:'codex',basis:'cumulative',model:null,
    tokens:{input:1,output:2,cache_read:0,cache_write:0,reasoning:null,total:3},breakdown:null,context:null,updated_at:null}};
  let current=true;
  const first=f.c.readAgentUsage(target,()=>current);await tick();
  const sent=socket.sent.filter(request=>request.method==='agent_usage');
  expect(sent).toHaveLength(1);expect(sent[0]!.params).toEqual(target);
  socket.reply(sent[0]!.id,value);await expect(first).resolves.toEqual(value);
  const late=f.c.readAgentUsage(target,()=>current);await tick();
  const second=socket.sent.filter(request=>request.method==='agent_usage').at(-1)!;
  expect(second.id).not.toBe(sent[0]!.id);current=false;socket.reply(second.id,value);
  await expect(late).rejects.toMatchObject({code:'stale_connection'});
});

it('reads native system resources with empty params and fences an invalidated reply', async () => {
  const f=fixture();await f.ready();const socket=f.sockets[0]!,normal=socket.handler;
  socket.handler=request=>{if(request.method!=='system_resources')normal(request);};
  const system={version:1,sampled_at_ms:1,cpu_percent:null,cpu_count:null,physical_cpu_count:null,memory_total_bytes:null,memory_available_bytes:null,server_rss_bytes:null,uptime_seconds:null,load_average:null,hostname:null,is_wsl:false};
  let active=true;const first=f.c.readSystemResources(()=>active);await tick();
  const request=socket.sent.filter(r=>r.method==='system_resources').at(-1)!;expect(request.params).toEqual({});socket.reply(request.id,system);
  await expect(first).resolves.toMatchObject({sampledAt:1,cpuCount:null,memoryTotalBytes:null});
  const later=f.c.readSystemResources(()=>active);await tick();const stale=socket.sent.filter(r=>r.method==='system_resources').at(-1)!;active=false;socket.reply(stale.id,system);await expect(later).rejects.toMatchObject({code:'stale_connection'});
});


it('native adapter preserves rapid keystrokes behind a held input receipt', async () => {
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const port=nativeConnection(f.c,{active:()=>P,frame:()=>undefined});
  const view={workspaceId:W,tabId:T,visible:[{paneId:P,cols:2,rows:1,pixelWidth:20,pixelHeight:10}]};
  await port.request('client.view',view);
  port.sendInput(P,'A');await tick();
  const first=socket.sent.filter(frame=>frame.method==='pane_input');expect(first).toHaveLength(1);
  const text='0123456789abcdef'.repeat(4)+'\r';
  for(const character of text)port.sendInput(P,character);
  expect(f.notices).not.toContain('input_limit');
  f.setInputReply(true);socket.reply(first[0]!.id,{accepted_bytes:1});
  await tick();await tick();
  const frames=socket.sent.filter(frame=>frame.method==='pane_input');
  const bytes=Buffer.concat(frames.map(frame=>Buffer.from(String(frame.params!.data_base64),'base64url')));
  expect(bytes.toString()).toBe('A'+text);
  expect(f.notices).not.toContain('input_limit');
});

it('native adapter never revives queued input after graph ownership changes back', async () => {
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const port=nativeConnection(f.c,{active:()=>P,frame:()=>undefined});
  const view={workspaceId:W,tabId:T,visible:[{paneId:P,cols:2,rows:1,pixelWidth:20,pixelHeight:10}]};
  await port.request('client.view',view);
  port.sendInput(P,'A');await tick();
  const first=socket.sent.filter(frame=>frame.method==='pane_input');expect(first).toHaveLength(1);
  port.sendInput(P,'OLD');
  await port.setGraphView(true,[P],P);await port.setGraphView(false,[],null);
  port.sendInput(P,'NEW');
  f.setInputReply(true);socket.reply(first[0]!.id,{accepted_bytes:1});
  await tick();await tick();
  const frames=socket.sent.filter(frame=>frame.method==='pane_input');
  const bytes=Buffer.concat(frames.map(frame=>Buffer.from(String(frame.params!.data_base64),'base64url')));
  expect(bytes.toString()).toBe('ANEW');
  expect(f.notices).not.toContain('input_limit');
});


it('Kitty physical repeat retains every encoded key behind a held input receipt', async () => {
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const textarea={},term={textarea} as unknown as Terminal;
  vi.stubGlobal('navigator',{});vi.stubGlobal('document',{activeElement:textarea,addEventListener:()=>{}});
  try {
    const registry={get:()=>({term}),isVisible:()=>true} as unknown as TerminalRegistry;
    const h=header();h.input.report_all_keys_as_escape=true;h.input.report_event_types=true;h.input.report_associated_text=true;
    const snapshot={header:h,rows:new Map(),exit:null,error:null,reset:false} as import('../src/protocol').Snapshot;
    const keyboard=new NativeKeyboardInput(f.c,()=>registry,()=>snapshot,()=>true);
    const event=(repeat:boolean)=>({type:'keydown',key:'a',code:'KeyA',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat,isComposing:false,keyCode:65,getModifierState:()=>false,preventDefault(){}} as KeyboardEventLike);
    expect(keyboard.key(event(false),term,P)).toBe(false);await tick();
    const first=socket.sent.filter(frame=>frame.method==='pane_input');expect(first).toHaveLength(1);
    for(let n=0;n<32;n++)expect(keyboard.key(event(true),term,P)).toBe(false);
    snapshot.header.input.report_associated_text=false;
    for(let n=0;n<32;n++)expect(keyboard.key(event(true),term,P)).toBe(false);
    expect(f.notices).not.toContain('input_limit');
    f.setInputReply(true);socket.reply(first[0]!.id,{accepted_bytes:Buffer.from(String(first[0]!.params!.data_base64),'base64url').length});
    await tick();await tick();
    const frames=socket.sent.filter(frame=>frame.method==='pane_input');
    const actual=Buffer.concat(frames.map(frame=>Buffer.from(String(frame.params!.data_base64),'base64url'))).toString();
    expect(actual).toBe('\x1b[97;1:1;97u'+'\x1b[97;1:2;97u'.repeat(32)+'\x1b[97;1:2u'.repeat(32));
    expect(f.notices).not.toContain('input_limit');
  } finally {vi.unstubAllGlobals();}
});

it('Kitty input cannot revive a queued key after its owner became invalid', async () => {
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const textarea={},term={textarea} as unknown as Terminal;
  vi.stubGlobal('navigator',{});vi.stubGlobal('document',{activeElement:textarea,addEventListener:()=>{}});
  try {
    const registry={get:()=>({term}),isVisible:()=>true} as unknown as TerminalRegistry;
    const h=header();h.input.report_all_keys_as_escape=true;h.input.report_event_types=true;h.input.report_associated_text=true;
    const snapshot={header:h,rows:new Map(),exit:null,error:null,reset:false} as import('../src/protocol').Snapshot;
    let allowed=true;const keyboard=new NativeKeyboardInput(f.c,()=>registry,()=>snapshot,()=>allowed);
    const event=(key:string,code:string)=>({type:'keydown',key,code,location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat:false,isComposing:false,keyCode:key.toUpperCase().charCodeAt(0),getModifierState:()=>false,preventDefault(){}} as KeyboardEventLike);
    keyboard.key(event('a','KeyA'),term,P);await tick();
    const first=socket.sent.filter(frame=>frame.method==='pane_input');expect(first).toHaveLength(1);
    keyboard.key(event('b','KeyB'),term,P);allowed=false;expect(keyboard.key(event('c','KeyC'),term,P)).toBeNull();
    allowed=true;keyboard.key(event('d','KeyD'),term,P);
    f.setInputReply(true);socket.reply(first[0]!.id,{accepted_bytes:Buffer.from(String(first[0]!.params!.data_base64),'base64url').length});
    await tick();await tick();
    const frames=socket.sent.filter(frame=>frame.method==='pane_input');
    const actual=Buffer.concat(frames.map(frame=>Buffer.from(String(frame.params!.data_base64),'base64url'))).toString();
    expect(actual).toBe('\x1b[97;1:1;97u'+'\x1b[100;1:1;100u');
  } finally {vi.unstubAllGlobals();}
});

it('Kitty rejected input on a different pane does not revoke the active key release', async () => {
  const f=fixture();await f.selected();const socket=f.sockets[0]!;
  const textarea={},term={textarea} as unknown as Terminal,other={textarea:{}} as unknown as Terminal;
  vi.stubGlobal('navigator',{});vi.stubGlobal('document',{activeElement:textarea,addEventListener:()=>{}});
  try {
    const registry={get:(pane:string)=>pane===P?{term}:undefined,isVisible:(pane:string)=>pane===P} as unknown as TerminalRegistry;
    const h=header();h.input.report_all_keys_as_escape=true;h.input.report_event_types=true;h.input.report_associated_text=true;
    const snapshot={header:h,rows:new Map(),exit:null,error:null,reset:false} as import('../src/protocol').Snapshot;
    const keyboard=new NativeKeyboardInput(f.c,()=>registry,pane=>pane===P?snapshot:null,()=>true);
    const event=(type:string)=>({type,key:'a',code:'KeyA',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat:false,isComposing:false,keyCode:65,getModifierState:()=>false,preventDefault(){}} as KeyboardEventLike);
    expect(keyboard.key(event('keydown'),term,P)).toBe(false);await tick();
    expect(keyboard.key(event('keydown'),other,'66666666-6666-4666-8666-666666666666')).toBeNull();
    expect(keyboard.key(event('keyup'),term,P)).toBe(false);await tick();await tick();
    const frames=socket.sent.filter(frame=>frame.method==='pane_input');
    const actual=Buffer.concat(frames.map(frame=>Buffer.from(String(frame.params!.data_base64),'base64url'))).toString();
    expect(actual).toBe('\x1b[97;1:1;97u'+'\x1b[97;1:3u');
  } finally {vi.unstubAllGlobals();}
});

it('guards a checked parent prompt and never resends an unknown receipt', async () => {
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;
  const target={workspace_id:W,pane_id:P,run_id:R,agent_id:'00000000-0000-4000-8000-000000000101',source:{kind:'codex' as const,session_id:'parent',report_revision:C},tab_id:T,project_dir:'/work',name:'worker'};
  let current=false,sends=0;
  await expect(f.c.checkedParentPrompt(target,'hello',()=>current,()=>{sends++;})).rejects.toMatchObject({code:'stale_connection'});
  expect(socket.sent.filter(x=>x.method==='agent_prompt_checked')).toHaveLength(0);
  current=true;
  socket.handler=request=>{if(request.method==='agent_prompt_checked')queueMicrotask(()=>socket.reply(request.id,{target:{workspace_id:W,pane_id:P,run_id:R,agent_id:target.agent_id},expected_bytes:6,write:{outcome:'unknown'}}));};
  expect(await f.c.checkedParentPrompt(target,'hello',()=>current,()=>{sends++;})).toBe('unknown');
  expect(sends).toBe(1);expect(socket.sent.filter(x=>x.method==='agent_prompt_checked')).toHaveLength(1);
});

it('checks full written bytes and receipt target', async () => {
  const {checkedPromptReceipt}=await import('../src/client');
  const target={workspace_id:W,pane_id:P,run_id:R,agent_id:'00000000-0000-4000-8000-000000000101',source:{kind:'codex' as const,session_id:'parent',report_revision:C},tab_id:T,project_dir:'/work',name:'worker'};
  const receipt={target:{workspace_id:W,pane_id:P,run_id:R,agent_id:target.agent_id},expected_bytes:6,write:{outcome:'written',bytes:6}};
  const outcome=checkedPromptReceipt(receipt,target,'hello');expect(outcome).toBe('written');
  expect(()=>checkedPromptReceipt({...receipt,write:{outcome:'written',bytes:5}},target,'hello')).toThrow(ProtocolError);
  expect(()=>checkedPromptReceipt({...receipt,target:{...receipt.target,run_id:T}},target,'hello')).toThrow(ProtocolError);
});

it('preserves partial receipts and rejects invalid prompt text', async () => {
  const {checkedPromptReceipt,checkedPromptText}=await import('../src/client');
  const target={workspace_id:W,pane_id:P,run_id:R,agent_id:'00000000-0000-4000-8000-000000000101',source:{kind:'codex' as const,session_id:'parent',report_revision:C},tab_id:T,project_dir:'/work',name:'worker'};
  const receipt={target:{workspace_id:W,pane_id:P,run_id:R,agent_id:target.agent_id},expected_bytes:6,write:{outcome:'partial',bytes:2}};
  expect(checkedPromptReceipt(receipt,target,'hello')).toBe('partial');
  expect(()=>checkedPromptText('  \n')).toThrow(ProtocolError);
  expect(()=>checkedPromptText('bad\x1b')).toThrow(ProtocolError);
  expect(()=>checkedPromptText('x'.repeat(8193))).toThrow(ProtocolError);
});

it('settles a sent checked prompt on its physical connection after its UI owner changes', async () => {
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;
  const target={workspace_id:W,pane_id:P,run_id:R,agent_id:'00000000-0000-4000-8000-000000000101',source:{kind:'codex' as const,session_id:'parent',report_revision:C},tab_id:T,project_dir:'/work',name:'worker'};
  let current=true;socket.handler=()=>{};
  const pending=f.c.checkedParentPrompt(target,'hello',()=>current,()=>{});await tick();
  const request=socket.sent.find(x=>x.method==='agent_prompt_checked');expect(request).toBeDefined();
  current=false;socket.reply(request!.id,{target:{workspace_id:W,pane_id:P,run_id:R,agent_id:target.agent_id},expected_bytes:6,write:{outcome:'written',bytes:6}});
  expect(await pending).toBe('written');expect(socket.sent.filter(x=>x.method==='agent_prompt_checked')).toHaveLength(1);
});


it('uses native child control and settles a held accepted receipt after owner retirement',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;let current=true, sent:Sent|undefined;
  socket.handler=value=>{if(value.method==='child_send')sent=value;};
  const pending=f.c.sendChildControl({workspace_id:W,pane_id:P,run_id:R},C,T,C,T,'hello',()=>current);await tick();
  expect(sent?.method).toBe('child_send');expect(sent?.params).toEqual({workspace_id:W,pane_id:P,run_id:R,agent_id:C,report_revision:T,lease_id:C,request_id:T,text:'hello'});
  current=false;socket.reply(sent!.id,{version:1,status:'accepted',reason:'accepted',turn_id:'turn-1'});
  expect(await pending).toEqual({status:'accepted',reason:'accepted',turnId:'turn-1'});
  expect(socket.sent.filter(row=>row.method.includes('.subagent'))).toHaveLength(0);
});
it('does not dispatch a retired child and does not replay an unknown receipt',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;
  await expect(f.c.previewChildControl({workspace_id:W,pane_id:P,run_id:R},C,T,()=>false)).rejects.toMatchObject({code:'stale_connection'});
  expect(socket.sent.filter(row=>row.method==='child_control')).toHaveLength(0);
  socket.handler=value=>{if(value.method==='child_send')queueMicrotask(()=>socket.reply(value.id,{version:1,status:'accepted',reason:'accepted',turn_id:null}));};
  await expect(f.c.sendChildControl({workspace_id:W,pane_id:P,run_id:R},C,T,C,T,'hello',()=>true)).rejects.toMatchObject({code:'outcome_unknown'});
  expect(socket.sent.filter(row=>row.method==='child_send')).toHaveLength(1);
});


it('requests a strict account snapshot and discards a retired connection receipt',async()=>{
 const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;let request:Sent|undefined,current=true;
 socket.handler=value=>{if(value.method==='agent_usage_accounts')request=value;};
 const pending=f.c.readUsageAccounts(()=>current);await tick();expect(request?.params).toEqual({});
 current=false;socket.reply(request!.id,{version:1,accounts:[],partial:false,scanning:false,observed_at_ms:10});
 await expect(pending).rejects.toMatchObject({code:'stale_connection'});
 expect(socket.sent.filter(v=>v.method==='agent_usage_accounts')).toHaveLength(1);
});

it('uses strict native statusline requests and preserves an ambiguous mutation outcome', async () => {
  const f = fixture(); await f.ready(); const socket = f.sockets.at(-1)!;
  const status = {agents:{claude:{cli:'detected',hook:'installed'},codex:{cli:'unknown',hook:'unknown'},copilot:{cli:'not_detected',hook:'not_installed'},agy:{cli:'detected',hook:'installed'},muse:{cli:'unknown',hook:'not_installed'},grok:{cli:'unknown',hook:'not_installed'},cursor:{cli:'unknown',hook:'not_installed'}},status_line:'none'};
  socket.handler = value => queueMicrotask(() => {
    if (value.method === 'agent_integrations_status') socket.reply(value.id,status);
    else if (value.method === 'agent_statusline_install') socket.reply(value.id,{outcome:'partial'});
    else if (value.method === 'agent_statusline_uninstall') socket.reply(value.id,{outcome:'fabricated'});
    else if (value.method === 'agent_hook_change') socket.reply(value.id,{outcome:'committed'});
  });
  const current = f.c.localManagementConnection();
  expect(await f.c.readIntegrations(current)).toEqual(status);
  expect(await f.c.changeStatusline('install',current)).toBe('partial');
  await expect(f.c.changeStatusline('uninstall',current)).rejects.toMatchObject({code:'outcome_unknown'});
  expect(await f.c.changeAgentHook('agy','install',current)).toBe('committed');
  const sent = socket.sent.filter(x => x.method.startsWith('agent_'));
  expect(sent.map(x => [x.method,x.params])).toEqual([
    ['agent_integrations_status',{}],['agent_statusline_install',{}],['agent_statusline_uninstall',{}],
    ['agent_hook_change',{kind:'agy',action:'install'}],
  ]);
});

it('reads account cost with an exact key and fences selection before the wire send',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;const key='0123456789abcdef';
  const result={version:1,account_key:key,total_usd:0,sessions:1,unpriced_sessions:0,by_model:[],by_effort:[],partial:false,scanning:false,as_of_ms:12};
  socket.handler=value=>queueMicrotask(()=>socket.reply(value.id,result));
  expect((await f.c.readUsageAccountCost(key,()=>true)).totalUsd).toBe(0);
  expect(socket.sent.filter(v=>v.method==='agent_usage_account_cost').at(-1)?.params).toEqual({account_key:key});
  const before=socket.sent.length;
  await expect(f.c.readUsageAccountCost(key,()=>false)).rejects.toMatchObject({code:'stale_connection'});
  expect(socket.sent.length).toBe(before);
});

it('sends strict insight filters once and rejects an outdated owner before send',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;
  const params={from:'2026-01-01',to:'2026-01-30',timezone:'UTC'};
  const group={key:'total',label:'total',input:0,output:0,cache_read:0,cache_write:0,total:0,calls:0,tools:0,errors:0,known_results:0};
  const response={version:1,...params,as_of_ms:1,partial:false,collecting:false,retained_from:'2025-01-01',unsupported_kinds:['muse','agy'],activity:{started:0,completed:0,aborted:0,failed:0},totals:group,previous:group,by_day:[],by_day_role:[],previous_by_day:[],by_kind:[],by_model:[],by_project:[],by_account:[],by_role:[],by_hour:[],tools:[],sessions:[],coverage:[],options:{kinds:[],models:[],projects:[],accounts:[]}};
  socket.handler=value=>queueMicrotask(()=>socket.reply(value.id,response));
  expect((await f.c.readUsageInsights(params,()=>true)).unsupportedKinds).toEqual(['muse','agy']);
  const sent=socket.sent.filter(row=>row.method==='agent_usage_insights');
  expect(sent).toHaveLength(1);expect(sent[0]!.params).toEqual({...params,kind:null,model:null,project:null,account:null,role:null,session:null});
  await expect(f.c.readUsageInsights(params,()=>false)).rejects.toMatchObject({code:'stale_connection'});
  expect(socket.sent.filter(row=>row.method==='agent_usage_insights')).toHaveLength(1);
});

it('cancels one explicit usage report on the original socket without automatic replay',async()=>{
 const f=fixture();await f.ready();const socket=f.sockets.at(-1)!;
 let requestId=0;
 socket.handler=value=>{
  if(value.method==='agent_usage_analysis_generate'){requestId=value.id;return;}
  if(value.method==='agent_usage_analysis_cancel')queueMicrotask(()=>{socket.reply(value.id,{cancelled:true});socket.frame({id:requestId,error:{code:'cancelled'}});});
 };
 const abort=new AbortController();const pending=f.c.generateUsageReport({kind:'claude',model:'',accountKey:null,insights:null},()=>true,abort.signal);
 await tick();expect(requestId).toBeGreaterThan(0);abort.abort();await expect(pending).rejects.toMatchObject({code:'agent_cancelled'});await tick();
 expect(socket.sent.filter(v=>v.method==='agent_usage_analysis_generate')).toHaveLength(1);
 expect(socket.sent.filter(v=>v.method==='agent_usage_analysis_cancel').map(v=>v.params)).toEqual([{request_id:requestId}]);
});

it('completes a visible non-active notification handover without taking input', async () => {
  const f = fixture(); await f.ready(); const socket = multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const lease = await f.c.prepareNotification(notice, () => true, async () => true);
  expect(lease.promote()).toBe(true);
  await f.c.view([Q], null);
  expect(f.c.canResize(Q, R)).toBe(false);
  const prior = socket.sent.filter(item => item.method === 'pane_subscribe').length;
  expect(await f.c.completeNotificationHandover(notice, () => true)).toBe(true);
  expect(f.c.canResize(Q, R)).toBe(true);
  expect(() => f.c.input(Q, new Uint8Array([66]))).toThrow(OperationError);
  expect(socket.sent.filter(item => item.method === 'pane_subscribe')).toHaveLength(prior);
  await f.c.view([Q], Q);
  f.c.input(Q, new Uint8Array([66])); await tick();
  expect(socket.sent.filter(item => item.method === 'pane_input').at(-1)?.params?.pane_id).toBe(Q);
  lease.release();
});

it('retires a non-active notification paint if its owner changes during the paint', async () => {
  const f = fixture(); await f.ready(); multi(f); await f.c.view([P], P);
  f.setHttp(path => Response.json(path.endsWith('/status')
    ? { pane_id: Q, run_id: R, status: 'running', pid: 123, exit: null, terminal: null, error: null }
    : { authenticated: true }));
  let current = true, finish!: (painted: boolean) => void;
  const notice = { workspace_id: W, pane_id: Q, run_id: R, notice_id: C, kind: 'waiting' as const };
  const lease = await f.c.prepareNotification(notice, () => current, async () => true);
  expect(lease.promote()).toBe(true); await f.c.view([Q], null);
  f.hooks.render = () => new Promise(resolve => { finish = resolve; });
  const painting = f.c.completeNotificationHandover(notice, () => current);
  await vi.waitFor(() => expect(finish).toBeTypeOf('function'));
  current = false; finish(true);
  await expect(painting).rejects.toMatchObject({ code: 'stale_connection' });
  expect(f.c.canResize(Q, R)).toBe(false); lease.release();
});

it('shares one subscription and ACK with embedded observers and repaints ordinary on promotion', async () => {
  const f=fixture(); await f.ready();
  let a=0,b=0;
  const first=await f.c.observeEmbeddedTerminal(P,R,()=>true,async (_s,current)=>{a++;return current();});
  const second=await f.c.observeEmbeddedTerminal(P,R,()=>true,async (_s,current)=>{b++;return current();});
  await tick();
  const socket=f.sockets[0]!;
  expect(socket.sent.filter(x=>x.method==='pane_subscribe')).toHaveLength(1);
  expect(socket.sent.filter(x=>x.method==='pane_ack')).toHaveLength(1);
  expect(a).toBeGreaterThan(0);expect(b).toBeGreaterThan(0);
  expect(f.c.canResize(P,R)).toBe(false);
  await f.c.view([P],P);
  expect(f.rendered).toHaveLength(1);expect(f.c.canResize(P,R)).toBe(true);
  first.release();second.release();await tick();
  expect(socket.sent.filter(x=>x.method==='pane_unsubscribe')).toHaveLength(0);
});

it('stops remaining embedded input when focus is revoked between transport chunks', async () => {
  const f=fixture();await f.ready();let focused=true;
  const mount=await f.c.observeEmbeddedTerminal(P,R,()=>true,async (_s,current)=>current());
  await tick();f.setInputReply(false);
  mount.input(new Uint8Array(16384),()=>focused);await tick();
  const socket=f.sockets[0]!, sent=socket.sent.filter(x=>x.method==='pane_input');
  expect(sent).toHaveLength(1);focused=false;
  socket.reply(sent[0]!.id,{accepted_bytes:Buffer.from(String(sent[0]!.params!.data_base64),'base64url').length});
  await tick();expect(socket.sent.filter(x=>x.method==='pane_input')).toHaveLength(1);mount.release();
});

it('shares the initial status and subscription between simultaneous embedded mounts', async () => {
  const f=fixture(); await f.ready();
  let finish!: (value:Response)=>void; let reads=0;
  const status={pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null};
  f.setHttp(path=>{if(!path.endsWith('/status'))return Response.json({authenticated:true});
    if(++reads===1)return new Promise<Response>(resolve=>{finish=resolve;});return Response.json(status);});
  const a=f.c.observeEmbeddedTerminal(P,R,()=>true,async (_snapshot,current)=>current());
  await tick();
  const b=f.c.observeEmbeddedTerminal(P,R,()=>true,async (_snapshot,current)=>current());
  await tick();finish(Response.json(status));
  const [one,two]=await Promise.all([a,b]);await tick();
  const socket=f.sockets[0]!;
  expect(socket.sent.filter(row=>row.method==='pane_subscribe')).toHaveLength(1);
  expect(socket.sent.filter(row=>row.method==='pane_ack')).toHaveLength(1);
  one.release();two.release();
});

it('fences old local reads and accepted writes even after returning to the same root environment', async () => {
  const {MachineTransport}=await import('../src/machine-scope');
  const {machineScope}=await import('../src/machine-model');
  const f=fixture(); await f.selected();
  let finishRead!:(v:Response)=>void,finishWrite!:(v:Response)=>void;
  f.setHttp((path)=>new Promise(resolve=>{if(path.endsWith('/login'))finishWrite=resolve;else finishRead=resolve;}));
  const read=f.c.fileScope(W); const write=f.c.authenticate('test');
  const scope=machineScope({scope_id:W,runtime_id:T,machine_id:P,profile_generation:R,connection_id:C,peer_instance_id:FD,capabilities:['workspace-v1','terminal-v1','files-read-v1']});
  const transport=new MachineTransport(scope,vi.fn<typeof fetch>(),()=>new FakeSocket());
  const first=f.c.retireTarget(); expect(f.sockets[0]!.closed).toBe(true);
  expect(f.c.state).toBeNull(); expect(f.c.connectionId).toBeNull();
  f.c.installTarget(first,{kind:'machine',transport});
  const second=f.c.retireTarget(); f.c.installTarget(second,{kind:'local'});
  finishRead(Response.json(fileScopeFixture())); finishWrite(Response.json({authenticated:true}));
  await expect(read).rejects.toMatchObject({code:'stale_connection'});
  await expect(write).rejects.toMatchObject({code:'outcome_unknown'});
  expect(()=>f.c.input(P,new Uint8Array([65]))).toThrow();
});

it('does not let late remote results or unsupported requests borrow the root transport', async () => {
  const {MachineTransport}=await import('../src/machine-scope');
  const {machineScope}=await import('../src/machine-model');
  const f=fixture();
  let finish!:(value:Response)=>void;
  const remoteFetch=vi.fn<typeof fetch>().mockImplementation((path)=>String(path).endsWith('/api/v1/session') ? Promise.resolve(Response.json({authenticated:true})) : new Promise(resolve=>{finish=resolve;}));
  const scope=machineScope({scope_id:W,runtime_id:T,machine_id:P,profile_generation:R,connection_id:C,peer_instance_id:FD,capabilities:['workspace-v1','terminal-v1','files-read-v1']});
  const socket=new FakeSocket();
  socket.handler=value=>queueMicrotask(()=>socket.reply(value.id,value.method==='state_read'?domain():{pong:true}));
  const transport=new MachineTransport(scope,remoteFetch,()=>socket);
  f.c.installTarget(f.c.retireTarget(),{kind:'machine',transport});
  await f.c.start(); socket.frame({event:'welcome',connection_id:C}); await tick();
  await vi.waitFor(()=>expect({phase:f.c.phase,notices:f.notices,sent:socket.sent}).toMatchObject({phase:'ready'}));
  const old=f.c.fileScope(W);
  await expect(f.c.authenticate('test')).rejects.toMatchObject({code:'unsupported'});
  expect(f.fetches).toHaveLength(0);
  f.c.installTarget(f.c.retireTarget(),{kind:'local'});
  finish(Response.json(fileScopeFixture()));
  await expect(old).rejects.toMatchObject({code:'stale_connection'});
  expect(f.fetches).toHaveLength(0);
});

it('retains view intent over same-realm reconnect but retires it on explicit target change', async () => {
  const f=fixture(); await f.selected();
  const old=f.sockets[0]!; old.drop(); await tick();
  const next=f.sockets.at(-1)!; expect(next).not.toBe(old);
  next.frame({event:'welcome',connection_id:C}); await tick();
  expect(next.sent.some(s=>s.method==='pane_subscribe')).toBe(true);
  const token=f.c.retireTarget(); f.c.installTarget(token,{kind:'local'});
  await f.c.start(); const fresh=f.sockets.at(-1)!;
  fresh.frame({event:'welcome',connection_id:C}); await tick();
  expect(fresh.sent.some(s=>s.method==='pane_subscribe')).toBe(false);
});

it('fences the continuation after HTTP settles before pane start can refresh the next realm', async () => {
  const f=fixture(); await f.selected();
  f.setHttp(()=>Response.json({started:true}));
  const before=f.fetches.filter(x=>x.path.endsWith('/status')).length;
  const access=f.c as unknown as {http:(...args:unknown[])=>Promise<unknown>};
  const original=access.http.bind(f.c);
  access.http=async (...args)=>{
    const result=await original(...args);
    f.c.installTarget(f.c.retireTarget(),{kind:'local'});
    return result;
  };
  await expect(f.c.startPane(P)).rejects.toMatchObject({code:'outcome_unknown'});
  expect(f.fetches.filter(x=>x.path.endsWith('/status'))).toHaveLength(before);
  expect(f.c.phase).toBe('offline');
});

it('does not open or retire the replacement realm after an old login or logout response', async () => {
  for(const action of ['login','logout'] as const){
    const f=fixture(); await f.ready();
    f.setHttp(()=>Response.json({authenticated:action==='login'}));
    const access=f.c as unknown as {http:(...args:unknown[])=>Promise<unknown>};
    const original=access.http.bind(f.c);
    access.http=async (...args)=>{
      const result=await original(...args);
      f.c.installTarget(f.c.retireTarget(),{kind:'local'});
      return result;
    };
    await expect(action==='login'?f.c.login('test'):f.c.logout()).rejects.toMatchObject({code:'outcome_unknown'});
    expect(f.c.phase).toBe('offline');expect(f.sockets).toHaveLength(1);
  }
});

it('does not let a slow remote graph catalog hold fast observations or settings reads',async()=>{
  const f=fixture();await f.ready();const socket=f.sockets[0]!,pending:Sent[]=[];const original=socket.handler;
  socket.handler=command=>{if(command.method==='graph_remote_catalog_get'||command.method==='graph_links_get')pending.push(command);else original(command);};
  const catalog=f.c.graphRemoteCatalog(()=>true);await tick();
  await expect(f.c.graphRemoteCatalog(()=>true)).rejects.toMatchObject({code:'busy'});
  const observations=f.c.graphRemoteObservations(()=>true),settings=f.c.graphLinkSettings(()=>true);
  await tick();expect(pending).toHaveLength(3);
  const normal=pending.find(c=>c.method==='graph_remote_catalog_get' && !c.params)!;
  const fast=pending.find(c=>c.method==='graph_remote_catalog_get' && c.params?.observations_only===true)!;
  const graph=pending.find(c=>c.method==='graph_links_get')!;
  socket.reply(fast.id,{observations:[]});socket.reply(graph.id,{revision:1,paused:false,links:[]});
  expect(await observations).toEqual([]);expect((await settings).revision).toBe(1);
  socket.reply(normal.id,{machines:[]});expect(await catalog).toEqual({machines:[]});
});

it('retires a timed-out remote graph read without replay or renewing the connection',async()=>{
  const f=fixture();await f.ready();vi.useFakeTimers();const socket=f.sockets[0]!,pending:Sent[]=[];const original=socket.handler;
  socket.handler=command=>{if(command.method==='graph_remote_catalog_get')pending.push(command);else original(command);};
  const read=f.c.graphRemoteCatalog(()=>true);const outcome=read.catch(error=>error);await tick();expect(pending).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(11_000);expect(await outcome).toMatchObject({code:'unavailable'});
  socket.reply(pending[0]!.id,{machines:[]});await tick();expect(f.c.phase).toBe('ready');expect(pending).toHaveLength(1);
});
