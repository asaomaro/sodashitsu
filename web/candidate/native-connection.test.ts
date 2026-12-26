import { describe, expect, it, vi } from 'vitest';
import { LoginHttpError, type Client } from '../src/client';
import { nativeConnection } from './native-connection';
import type { Snapshot } from '../src/protocol';
import { domain, W } from '../tests/fixtures';

describe('native candidate connection', () => {
  it('routes all summary model catalogs with the requested refresh and reference source',async()=>{
    const readSummaryModelOptions=vi.fn(async(kind:string)=>({kind,models:[],source:kind==='copilot'?'reference':'cli',checked_at_ms:1}));
    const client={connectionId:'fixture-connection',readSummaryModelOptions} as unknown as Client;
    const port=nativeConnection(client);
    for(const kind of ['claude','codex','muse','agy','copilot','grok','cursor'] as const){
      const result=await port.request('agent.model_options',{kind,refresh:true});
      expect(readSummaryModelOptions).toHaveBeenLastCalledWith(kind,true,expect.any(Function));
      expect(result.source).toBe(kind==='copilot'?'reference':'cli');
      if(kind==='copilot')expect(result.message).toContain('現在の契約の候補とeffortは未取得');
    }
  });

  it('routes the five existing local report runners',async()=>{
    const generateUsageReport=vi.fn(async()=>({text:'ok',kind:'claude',model:'',updatedAt:1}));
    const client={localManagementConnection:()=>()=>true,generateUsageReport} as unknown as Client;
    const port=nativeConnection(client);
    for(const kind of ['claude','codex','muse','agy','copilot'] as const){
      await port.request('agent.usage_report',{settings:{kind,model:''}});
      expect(generateUsageReport).toHaveBeenLastCalledWith(expect.objectContaining({kind}),expect.any(Function),expect.any(AbortSignal));
    }
    expect(generateUsageReport).toHaveBeenCalledTimes(5);
  });

  it('routes usage insights only to the local current owner',async()=>{
    const readUsageInsights=vi.fn(async()=>({partial:true,collecting:true}));
    const client={localManagementConnection:()=>()=>true,readUsageInsights} as unknown as Client;
    const params={from:'2026-01-01',to:'2026-01-30',timezone:'UTC'};
    const local=nativeConnection(client,{active:()=>null,frame:()=>undefined,local:()=>true});
    await local.request('agent.usage_insights',params);
    expect(readUsageInsights).toHaveBeenCalledTimes(1);
    const remote=nativeConnection(client,{active:()=>null,frame:()=>undefined,local:()=>false});
    await expect(remote.request('agent.usage_insights',params)).rejects.toThrow();
    expect(readUsageInsights).toHaveBeenCalledTimes(1);
  });

  it('forwards the selected account cost through the local connection',async()=>{
    const readUsageAccountCost=vi.fn(async()=>({accountKey:'0123456789abcdef',sessions:0,unpricedSessions:0,byModel:[],byEffort:[],partial:false,scanning:false,asOf:10}));
    const client={localManagementConnection:()=>()=>true,readUsageAccountCost} as unknown as Client;
    const port=nativeConnection(client);
    expect((await port.request('agent.account_cost',{accountKey:'0123456789abcdef'})).totalUsd).toBeUndefined();
    expect(readUsageAccountCost).toHaveBeenCalledTimes(1);
  });

  it('projects actual integrations and reports partial or unknown mutations', async () => {
    const status = {agents:{claude:{cli:'detected',hook:'installed'},codex:{cli:'unknown',hook:'unknown'},copilot:{cli:'not_detected',hook:'not_installed'},agy:{cli:'detected',hook:'installed'},muse:{cli:'unknown',hook:'not_installed'},grok:{cli:'unknown',hook:'not_installed'},cursor:{cli:'unknown',hook:'not_installed'}},status_line:'none'} as const;
    const changeStatusline = vi.fn().mockResolvedValueOnce('partial').mockResolvedValueOnce('outcome_unknown');
    const changeAgentHook = vi.fn().mockResolvedValue('committed');
    const client = { localManagementConnection: () => () => true,
      readIntegrations: vi.fn(async () => status), changeStatusline, changeAgentHook } as unknown as Client;
    const port = nativeConnection(client);
    const projected = await port.request('agent_integration.status', {});
    expect(projected.agents.codex.installed).toBeNull();
    expect(projected.autoResumeEnabled).toBeNull();
    expect(projected.statusLine?.state).toBe('none');
    expect((await port.request('agent_integration.statusline_install', {})).message).toContain('一部');
    expect((await port.request('agent_integration.statusline_uninstall', {})).message).toContain('不明');
    await expect(port.request('agent_integration.statusline_install', {kind:'agy'})).rejects.toThrow();
    expect(changeStatusline).toHaveBeenCalledTimes(2);
    expect((await port.request('agent_integration.install', {kind:'agy'})).ok).toBe(true);
    expect(changeAgentHook).toHaveBeenCalledTimes(1);
    expect((await port.request('agent_integration.install', {kind:'muse'})).ok).toBe(true);
    expect(changeAgentHook).toHaveBeenLastCalledWith('muse','install',expect.any(Function));
    expect((await port.request('agent_integration.install', {kind:'claude'})).ok).toBe(true);
    expect(changeAgentHook).toHaveBeenLastCalledWith('claude','install',expect.any(Function));
    await expect(port.request('agent_integration.install', {kind:'bob'})).rejects.toThrow();
    expect(changeAgentHook).toHaveBeenCalledTimes(3);
    for (const kind of ['grok','cursor'] as const) {
      expect((await port.request('agent_integration.install', {kind})).ok).toBe(true);
      expect(changeAgentHook).toHaveBeenLastCalledWith(kind,'install',expect.any(Function));
    }
  });

  it('authenticates without starting and starts once for concurrent connect calls', async () => {
    let finish!: () => void;
    const start = vi.fn(() => new Promise<void>(resolve => { finish = resolve; }));
    const authenticate = vi.fn(async () => {});
    const port = nativeConnection({ authenticate, start } as unknown as Client);
    expect(await port.login('token')).toEqual({ ok: true });
    expect(authenticate).toHaveBeenCalledWith('token', undefined);
    expect(start).not.toHaveBeenCalled();
    port.connect(); port.connect();
    expect(start).toHaveBeenCalledTimes(1);
    finish();
  });

  it('passes additional login methods and reports HTTP and retry information', async () => {
    const authenticate = vi.fn(async () => {});
    const port = nativeConnection({ authenticate } as unknown as Client);
    expect(await port.login('code', 'otp')).toEqual({ ok: true });
    expect(authenticate).toHaveBeenCalledWith('code', 'otp');
    authenticate.mockRejectedValueOnce(new LoginHttpError(429, '17'));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'rate_limited', retryAfterSeconds: 17 });
    authenticate.mockRejectedValueOnce(new LoginHttpError(401, null));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'bad_token' });
    authenticate.mockRejectedValueOnce(new LoginHttpError(503, null));
    expect(await port.login('code', 'totp')).toEqual({ ok: false, reason: 'http_error', status: 503 });
    await expect(port.request('unknown.operation' as never, {} as never)).rejects.toThrow('Not connected');
  });

  it('updates active ownership on an unchanged view and resizes a later-painted pane', async () => {
    const limits = { min_columns: 2, max_columns: 200, max_rows: 100, visible_cells: 10000,
      allocated_cells: 1000000, scrollback: 1000 };
    const frame = (pane: string) => ({ header: { pane_id: pane, run_id: `run-${pane}`,
      cols: 80, rows: 24, limits } } as Snapshot);
    const frames = new Map([['a', frame('a')]]);
    const statuses = new Map([['a', { status: 'running', run_id: 'run-a' }], ['b', { status: 'running', run_id: 'run-b' }]]);
    const show = vi.fn(async () => {}), resize = vi.fn(async () => {});
    const client = { view: show, resize, statuses, connectionId: 'connection', canResize: () => true } as unknown as Client;
    let active = 'a';
    const port = nativeConnection(client, { active: () => active, frame: pane => frames.get(pane) });
    const payload = { workspaceId: 'workspace', tabId: 'tab', visible: [
      { paneId: 'a', cols: 80, rows: 24, pixelWidth: 800, pixelHeight: 480 },
      { paneId: 'b', cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 },
    ] };
    await port.request('client.view', payload);
    expect(resize).not.toHaveBeenCalled();
    frames.set('b', frame('b'));
    active = 'b';
    await port.request('client.view', payload);
    expect(show).toHaveBeenLastCalledWith(['a', 'b'], 'b');
    expect(resize).toHaveBeenCalledWith('b', 'run-b', 100, 30, 1000, 600);
  });
  it('keeps queued input current across a same-pane base commit but fences graph ownership changes', async () => {
    vi.stubGlobal('document', { hidden: false });
    try {
      const input = vi.fn((_pane: string, _bytes: Uint8Array, _current?: () => boolean) => {});
      const client = { view: vi.fn(async () => {}), input, connectionId: 'connection', statuses: new Map(),
        canResize: () => false } as unknown as Client;
      const port = nativeConnection(client, { active: () => 'base', frame: () => undefined });
      const base = { workspaceId: 'workspace', tabId: 'tab', visible: [
        { paneId: 'base', cols: 80, rows: 24, pixelWidth: 800, pixelHeight: 480 },
      ] };
      await port.request('client.view', base);
      port.sendInput('base', 'a');
      const baseGuard = input.mock.calls[0]![2]!;
      expect(baseGuard()).toBe(true);
      await port.request('client.view', base);
      expect(baseGuard()).toBe(true);
      await port.setGraphView(true, ['base', 'other'], 'base');
      expect(baseGuard()).toBe(false);
      port.sendInput('base', 'b');
      const graphGuard = input.mock.calls[1]![2]!;
      expect(graphGuard()).toBe(true);
      await port.setGraphView(true, ['base', 'other'], 'other');
      expect(graphGuard()).toBe(false);
      await port.setGraphView(true, ['base', 'other'], 'base');
      expect(graphGuard()).toBe(false);
      await port.setGraphView(true, ['base', 'other'], 'other');
      port.sendInput('other', 'c');
      const otherGuard = input.mock.calls[2]![2]!;
      expect(otherGuard()).toBe(true);
      await port.setGraphView(false, [], null);
      expect(otherGuard()).toBe(false);
    } finally { vi.unstubAllGlobals(); }
  });

  it('keeps graph windows as the only view while base commits arrive, then restores the latest base', async () => {
    const show = vi.fn(async () => {});
    const client = { view: show, connectionId: 'c', statuses: new Map(), canResize: () => false } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'base', frame: () => undefined });
    const base = { workspaceId: 'w', tabId: 't', visible: [{ paneId: 'base', cols: 80, rows: 24, pixelWidth: 800, pixelHeight: 480 }] };
    await port.request('client.view', base);
    await port.setGraphView(true, ['window', 'other'], 'window');
    await port.request('client.view', base);
    expect(show).toHaveBeenLastCalledWith(['window', 'other'], 'window');
    await port.setGraphView(true, ['window', 'other'], 'other');
    expect(show).toHaveBeenLastCalledWith(['window', 'other'], 'other');
    await port.setGraphView(false, [], null);
    expect(show).toHaveBeenLastCalledWith(['base'], 'base');
  });

  it('serializes an accepted graph resize and reapplies the later size even before a new frame', async () => {
    const limits = { min_columns: 2, max_columns: 200, max_rows: 100, visible_cells: 10000, allocated_cells: 1000000, scrollback: 1000 };
    const frame = { header: { pane_id: 'a', run_id: 'run-a', cols: 80, rows: 24, limits } } as Snapshot;
    let finish!: () => void;
    const grid = vi.fn((_pane: string,_run: string,_lease: string,operation: string) => Promise.resolve({status:operation==='release'?'released':'updated',generation:2n}));
    grid.mockImplementationOnce(() => new Promise(resolve => { finish = () => resolve({status:'acquired',generation:1n}); }));
    const client = { view: vi.fn(async () => {}), paneGrid:grid, onPaneGridChanged:()=>()=>{}, report:vi.fn(), connectionId: 'c', canResize: () => true } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'a', frame: () => frame });
    await port.setGraphView(true, ['a'], 'a');
    const first = port.resizeGraphPane('a', 'run-a', { cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 }, () => true);
    await vi.waitFor(() => expect(grid).toHaveBeenCalledTimes(1));
    const second = port.resizeGraphPane('a', 'run-a', { cols: 80, rows: 24, pixelWidth: 800, pixelHeight: 480 }, () => true);
    finish(); await Promise.all([first, second]);
    await vi.waitFor(() => expect(grid).toHaveBeenCalledTimes(2));
    expect(grid).toHaveBeenLastCalledWith('a','run-a',grid.mock.calls[0]![2],'update',{cols:80,rows:24,pixel_width:800,pixel_height:480},expect.any(Function));
    await port.setGraphView(false,[],null);
  });

  it('stops resizing while mobile fit is disabled and requests a fresh measurement when enabled', async () => {
    const frame = { header: { pane_id: 'a', run_id: 'run-a', cols: 80, rows: 24,
      limits: { min_columns: 2, max_columns: 200, max_rows: 100, visible_cells: 10000, allocated_cells: 1000000, scrollback: 1000 } } } as Snapshot;
    const resize = vi.fn(async () => {}), refresh = vi.fn(), suppressed = vi.fn(async (_value: boolean) => {});
    const client = { view: vi.fn(async () => {}), resize, statuses: new Map([['a', { status: 'running', run_id: 'run-a' }]]),
      connectionId: 'connection', canResize: () => true } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'a', frame: () => frame, onFitChanged: refresh, onFitSuppressed: suppressed });
    const payload = { workspaceId: 'workspace', tabId: 'tab', visible: [{ paneId: 'a', cols: 100, rows: 30, pixelWidth: 1000, pixelHeight: 600 }] };
    await port.request('client.fit', { enabled: false });
    expect(suppressed).toHaveBeenLastCalledWith(true);
    await port.request('client.view', payload);
    expect(resize).not.toHaveBeenCalled();
    await port.request('client.fit', { enabled: true });
    expect(suppressed).toHaveBeenLastCalledWith(false);
    expect(refresh).toHaveBeenCalledTimes(1);
    await port.request('client.view', payload);
    expect(resize).toHaveBeenCalledWith('a', 'run-a', 100, 30, 1000, 600);
  });
  it('uses the native preview revision for one create and never retries an unknown outcome', async () => {
    const connection = { id: W, current: () => true }, state = domain();
    const worktree = vi.fn(async (request: {op:string}) => {
      if(request.op==='preview')return {status:'previewed',workspace_id:W,branch:'topic',path:'/tmp/topic',revision:'r1'};
      throw new Error('outcome unknown');
    });
    const port = nativeConnection({state,transferConnection:()=>connection,worktree} as unknown as Client);
    await expect(port.request('worktree.create',{workspaceId:W,branch:'topic'})).rejects.toThrow('outcome unknown');
    expect(worktree).toHaveBeenCalledTimes(2);
    expect(worktree.mock.calls[1]?.[0]).toEqual({op:'create',workspace_id:W,branch:'topic',expected_revision:'r1'});
  });
});

it('retains the worker DOM owner while app perspective removes terminal input and resize authority',async()=>{
 const input=vi.fn((_pane:string,_bytes:Uint8Array,_current?:()=>boolean)=>{}),show=vi.fn(async()=>{}),resize=vi.fn(async()=>{});let terminal=true;
 const client={view:show,input,resize,connectionId:'c',appGeneration:1,activePaneId:'worker',statuses:new Map([['worker',{status:'running',run_id:'run'}]]),canResize:()=>true} as unknown as Client;
 const port=nativeConnection(client,{active:()=> 'worker',terminalVisible:()=>terminal,frame:()=>undefined});
 const visible={workspaceId:'w',tabId:'t',visible:[{paneId:'worker',cols:80,rows:24,pixelWidth:800,pixelHeight:480}]};
 await port.request('client.view',visible);port.sendInput('worker','x');const previous=input.mock.calls[0]![2] as ()=>boolean;expect(previous()).toBe(true);
 terminal=false;await port.request('client.view',visible);expect(show).toHaveBeenLastCalledWith([],null);expect(previous()).toBe(false);
 port.sendInput('worker','y');expect(input).toHaveBeenCalledTimes(1);expect(resize).not.toHaveBeenCalled();
});

it('retires an old graph paint even when the same pane becomes current in the next realm',async()=>{
 let finish!:()=>void;
 const pending=new Promise<void>(resolve=>{finish=resolve;});
 const show=vi.fn().mockReturnValueOnce(pending).mockResolvedValue(undefined);
 const paint=vi.fn(async()=> 'painted');
 const client={view:show,paintGraphPane:paint,connectionId:'same'} as unknown as Client;
 const port=nativeConnection(client);
 const oldView=port.setGraphView(true,['pane'],'pane');
 const oldPaint=port.paintGraphPane('pane',()=>true);
 port.retireRealm();await port.setGraphView(true,['pane'],'pane');
 finish();await expect(oldView).rejects.toMatchObject({code:'stale_connection'});
 await expect(oldPaint).rejects.toMatchObject({code:'stale_connection'});expect(paint).not.toHaveBeenCalled();
 expect(await port.paintGraphPane('pane',()=>true)).toBe('painted');
});

it('does not let old fit or connect completions operate on a new realm',async()=>{
 let finishFit!:()=>void;const fitPending=new Promise<void>(resolve=>{finishFit=resolve;});
 const fits=vi.fn(),suppressed=vi.fn().mockResolvedValueOnce(undefined).mockReturnValueOnce(fitPending);
 const starts:(()=>void)[]=[];const start=vi.fn(()=>new Promise<void>(resolve=>starts.push(resolve)));
 const port=nativeConnection({start,report:vi.fn()} as unknown as Client,{active:()=>null,frame:()=>undefined,onFitSuppressed:suppressed,onFitChanged:fits});
 await port.request('client.fit',{enabled:false});
 const old=port.request('client.fit',{enabled:true});
 port.connect();port.retireRealm();port.connect();
 starts[0]!();await Promise.resolve();await Promise.resolve();port.connect();expect(start).toHaveBeenCalledTimes(2);
 finishFit();await old;expect(fits).not.toHaveBeenCalled();
 starts[1]!();
});

it('does not restore an old base view or accept a late custom catalogue after retirement',async()=>{
 let finish!:(v:unknown)=>void;const catalogue=new Promise(resolve=>{finish=resolve;});
 const show=vi.fn(async()=>{}),customCatalog=vi.fn(()=>catalogue);
 const client={view:show,customCatalog,connectionId:'same',statuses:new Map(),canResize:()=>false} as unknown as Client;
 const port=nativeConnection(client,{active:()=>null,frame:()=>undefined});
 await port.request('client.view',{workspaceId:'w',tabId:'t',visible:[]});
 await port.setGraphView(true,['pane'],'pane');
 const old=port.request('command.list',{});port.retireRealm();
 finish({commands:[],problem:null,revision:'old'});await expect(old).rejects.toMatchObject({code:'stale_connection'});
 await port.setGraphView(false,[],null);
 expect(show).toHaveBeenLastCalledWith([],null);
});
