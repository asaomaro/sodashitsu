import { C, W } from './fixtures';
import { describe, expect, it } from 'vitest';
import { cells, document, packet, parseJSON, ProtocolError, TerminalModel, type Begin, type Commit, type Packet } from '../src/protocol';
import { commit, domain, header, nativeRow, P, R, rows, style } from './fixtures';
const decode=(value:unknown)=>packet(JSON.stringify(value));
const apply=(model:TerminalModel,value:unknown,now=0)=>{
  const event=decode(value);if(!('event' in event)||!event.event.startsWith('terminal_'))throw Error('fixture');
  return model.apply(event as Begin|Commit|Extract<Packet,{event:'terminal_rows'}>,JSON.stringify(value).length,now);
};
function complete(model:TerminalModel){apply(model,header());apply(model,rows());return apply(model,commit())!;}
function model(){const value=new TerminalModel();value.expect(P,R);return value;}
describe('current native transaction',()=>{
  it('publishes only at commit and releases unreferenced rows while sharing unchanged objects',()=>{
    const m=model();expect(apply(m,header())).toBeNull();expect(apply(m,rows())).toBeNull();expect(m.current).toBeNull();
    const first=apply(m,commit())!;
    const next=header('7','1');next.normal.lines=['new'];
    apply(m,next);apply(m,rows([nativeRow('new',' b')],'7'));
    expect(m.current).toBe(first);
    const second=apply(m,commit('7'))!;
    expect(second.reset).toBe(false);expect(second.rows.size).toBe(2);expect(second.rows.has('normal')).toBe(false);
    expect(second.rows.get('alternate')).toBe(first.rows.get('alternate'));
  });
  it('requires consistent current row metadata',()=>{
    const row=nativeRow('normal');
    const missing:Record<string,unknown>={...row};delete missing.wide_wrap_pad;
    for(const bad of [missing,{...row,wide_wrap_pad:'false'},{...row,wide_wrap_pad:true},{...row,wrapped:true,wide_wrap_pad:true}]) {
      const m=model();apply(m,header());expect(()=>apply(m,rows([bad as unknown as typeof row]))).toThrow(ProtocolError);
    }
    const m=model();apply(m,header());expect(()=>apply(m,rows([{...row,text:'a ',wrapped:true,wide_wrap_pad:true}]))).not.toThrow();
  });
  it('retains exact UTF8 combining, wide and spacer column boundaries',()=>{
    const m=model();apply(m,header());
    const wide={...nativeRow('normal'),text:'界\u0301',cells:[22,0]};
    apply(m,rows([wide,nativeRow('alternate')]));const result=apply(m,commit())!;
    expect([...cells(result.rows.get('normal')!)]).toEqual([{text:'界́',width:2,column:0},{text:'',width:0,column:1}]);
  });
  it.each([
    ['missing row', (m:TerminalModel)=>{apply(m,header());apply(m,rows([nativeRow('normal')]));apply(m,commit());}],
    ['duplicate row', (m:TerminalModel)=>{apply(m,header());apply(m,rows([nativeRow('normal'),nativeRow('normal')]));}],
    ['unreferenced row', (m:TerminalModel)=>{apply(m,header());apply(m,rows([nativeRow('alien')]));}],
    ['commit without begin',(m:TerminalModel)=>apply(m,commit())],
    ['wrong run',(m:TerminalModel)=>apply(m,{...header(),run_id:P})],
    ['wrong pane',(m:TerminalModel)=>apply(m,{...header(),pane_id:R})],
    ['overlapping begin',(m:TerminalModel)=>{apply(m,header());apply(m,header());}],
    ['wrong base',(m:TerminalModel)=>{complete(m);apply(m,header('2','9'));}],
    ['nonincreasing sequence',(m:TerminalModel)=>{complete(m);apply(m,header('1','1'));}],
    ['initial nonnull base',(m:TerminalModel)=>apply(m,header('2','1'))],
    ['mismatched rows sequence',(m:TerminalModel)=>{apply(m,header());apply(m,rows(undefined,'2'));}],
    ['retransmitted existing key',(m:TerminalModel)=>{complete(m);apply(m,header('2','1'));apply(m,rows(undefined,'2'));}],
    ['expired transaction',(m:TerminalModel)=>{apply(m,header());apply(m,rows(),5001);}],
    ['UTF8 split',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'界 ',cells:[9,9]}]));}],
    ['control injection',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'\x1ba'}]));}],
    ['wide without continuation',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'界X',cells:[14,5]}]));}],
    ['orphan continuation at start',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'X',cells:[0,5]}]));}],
    ['orphan continuation at end',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'X',cells:[5,0]}]));}],
    ['double orphan continuation',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),text:'',cells:[0,0]}]));}],
    ['missing initial style',(m:TerminalModel)=>{apply(m,header());apply(m,rows([{...nativeRow('normal'),styles:[{column:1,style,hyperlink:null}]}]));}],
    ['reused key with different column count',(m:TerminalModel)=>{complete(m);const next=header('2','1');next.cols=3;apply(m,next);apply(m,commit('2'));}],
  ])('rejects %s',(_name,run)=>expect(()=>run(model())).toThrow(ProtocolError));
  it('bounds cumulative transaction bytes even with valid small frames',()=>{
    const m=model();const h=decode(header()) as Begin;m.apply(h,16*1024*1024,0);
    expect(()=>m.apply(commit(),1,0)).toThrow(ProtocolError);
  });
  it.each(['0','01','18446744073709551616','-1','1.0'])('rejects sequence %s',sequence=>expect(()=>decode({...header(),sequence})).toThrow(ProtocolError));
  it('checks exact fields, native limits, duplicate row order and malformed styles',()=>{
    expect(()=>decode({...header(),legacy:true})).toThrow(ProtocolError);
    const large=header();large.cols=4097;expect(()=>decode(large)).toThrow(ProtocolError);
    const duplicate=header();duplicate.alternate.lines=['normal'];expect(()=>decode(duplicate)).toThrow(ProtocolError);
    expect(()=>parseJSON('['.repeat(65)+'0'+']'.repeat(65))).toThrow(ProtocolError);
    expect(()=>parseJSON('"\ud800"')).toThrow(ProtocolError);
    expect(()=>decode({...header(),pane_id:'00000000-0000-0000-0000-000000000000'})).toThrow(ProtocolError);
  });
  it('starts a new subscription with a full snapshot, independently of the old sequence',()=>{
    const m=model();complete(m);m.expect(P,R);expect(complete(m).reset).toBe(true);
  });
});
describe('current domain',()=>{
  it('accepts native 16KiB text and validates references/uniqueness',()=>{
    const d=domain();d.snapshot.workspaces[0]!.label='a'.repeat(16384);expect(document(d)).toEqual(d);
    d.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id=R;expect(()=>document(d)).toThrow(ProtocolError);
  });
  it('rejects old schemas, missing nullable fields, aliases and duplicate IDs',()=>{
    expect(()=>document({...domain(),schema_version:0})).toThrow(ProtocolError);
    const missing=domain() as unknown as {snapshot:Record<string,unknown>};delete missing.snapshot.focus;expect(()=>document(missing)).toThrow(ProtocolError);
    const duplicate=domain();duplicate.snapshot.groups=[{id:P,label:'',collapsed:false}];expect(()=>document(duplicate)).toThrow(ProtocolError);
  });
});
describe('optional graphics in the current terminal commit', () => {
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg==';
  const graphics = {
    assets: [{ id: '1', cols: 2, rows: 1, data: png }],
    rows: [{ key: 'normal', spans: [{ image: '1', column: 0, length: 2, x: 0, y: 0 }] }],
  };

  it('commits assets alongside matching rows and removes a decoration-free update', () => {
    const m = model();
    apply(m, header()); apply(m, rows());
    expect(m.current).toBeNull();
    const visible = apply(m, { ...commit(), graphics })!;
    expect(visible.graphics?.assets.get('1')?.data).toBe(png);
    expect(visible.graphics?.rows.get('normal')).toEqual(graphics.rows[0]!.spans);
    apply(m, header('2', '1'));
    const text = apply(m, commit('2'))!;
    expect(text.rows).toEqual(visible.rows);
    expect(text.graphics).toBeUndefined();
    m.expect(P, P);
    expect(() => apply(m, { ...commit(), graphics })).toThrow(ProtocolError);
  });

  it.each([
    ['column beyond the announced grid', { column: 1 }],
    ['source beyond the declared image', { x: 1 }],
    ['unannounced asset', { image: '2' }],
  ])('rejects %s', (_case, patch) => {
    const m = model();
    apply(m, header()); apply(m, rows());
    const altered = structuredClone(graphics);
    Object.assign(altered.rows[0]!.spans[0]!, patch);
    expect(() => apply(m, { ...commit(), graphics: altered })).toThrow(ProtocolError);
    expect(m.current).toBeNull();
  });

  it('rejects a retired row, a repeated id, overlapping spans and a noncanonical payload', () => {
    for (const change of [
      (value: typeof graphics) => { value.rows[0]!.key = 'retired'; },
      (value: typeof graphics) => { value.assets.push(value.assets[0]!); },
      (value: typeof graphics) => { value.rows[0]!.spans.push(value.rows[0]!.spans[0]!); },
      (value: typeof graphics) => { value.assets[0]!.data = png.replace(/g==$/, 'h=='); },
    ]) {
      const m = model();
      apply(m, header()); apply(m, rows());
      const altered = structuredClone(graphics);
      change(altered);
      expect(() => apply(m, { ...commit(), graphics: altered })).toThrow(ProtocolError);
      expect(m.current).toBeNull();
    }
  });
});
it('accounts for pending and retained row payloads and releases them on clear or a new run',()=>{
 const m=model();expect(m.retainedBytes).toBe(0);
 apply(m,header());const begin=m.retainedBytes;expect(begin).toBeGreaterThan(0);
 apply(m,rows());expect(m.retainedBytes).toBeGreaterThan(begin);
 apply(m,commit());const current=m.retainedBytes;expect(current).toBeGreaterThan(begin);
 apply(m,header('2','1'));expect(m.retainedBytes).toBeGreaterThan(current);
 apply(m,rows([],'2'));apply(m,commit('2'));expect(m.retainedBytes).toBeGreaterThan(current*0.9);expect(m.retainedBytes).toBeLessThan(current*1.1);
 m.clear();expect(m.retainedBytes).toBe(0);m.expect(P,R);complete(m);expect(m.retainedBytes).toBeGreaterThan(0);m.expect(P,P);expect(m.retainedBytes).toBe(0);
});

describe('current native app and view document',()=>{
 function app(){const d=domain(),w=d.snapshot.workspaces[0]!,t=w.tabs[0]!;w.project_dir='/project';t.panes[0]!.content={kind:'app',binding:{id:R,extension_key:'opaque:app'}};t.views=[{id:C,extension_key:'opaque:view',view_id:'side',target:'tab',pane_id:P,placement:'float'}];return d;}
 it('accepts the current app/project/view shape with stable identity',()=>{const d=app();expect(document(d)).toEqual(d);expect(document(domain())).toEqual(domain());});
 it('validates the optional current app perspective against a unique app',()=>{
  for(const value of ['app','terminal'] as const){const d=app();d.snapshot.workspaces[0]!.tabs[0]!.app_perspective=value;expect(document(d)).toEqual(d);}
  for(const value of [null,'unknown']){const d=app() as any;d.snapshot.workspaces[0].tabs[0].app_perspective=value;expect(()=>document(d)).toThrow(ProtocolError);}
  const ordinary=domain();ordinary.snapshot.workspaces[0]!.tabs[0]!.app_perspective='app';expect(()=>document(ordinary)).toThrow(ProtocolError);
 });
 it('requires new fields and rejects old or mixed pane shapes',()=>{
  for(const field of ['project_dir','content','views','binding']){const d=app() as unknown as any,w=d.snapshot.workspaces[0],t=w.tabs[0],p=t.panes[0];delete (field==='project_dir'?w:field==='views'?t:field==='content'?p:p.content)[field];expect(()=>document(d)).toThrow(ProtocolError);}
  const d=app() as unknown as any;d.snapshot.workspaces[0].tabs[0].panes[0]={id:P,label:null,cwd:'/tmp',shell:'/bin/sh'};expect(()=>document(d)).toThrow(ProtocolError);
  const mixed=app() as unknown as any;mixed.snapshot.workspaces[0].tabs[0].panes[0].content.cwd='/tmp';expect(()=>document(mixed)).toThrow(ProtocolError);
 });
 it('includes main and view instance IDs in global UUID validation',()=>{for(const duplicate of [P,R,W]){const d=app();d.snapshot.workspaces[0]!.tabs[0]!.views[0]!.id=duplicate;expect(()=>document(d)).toThrow(ProtocolError);}});
 it('rejects invalid keys, declaration IDs, targets, project paths and byte limits',()=>{
  for(const key of ['', 'x\nkey','x'.repeat(2049)]){const d=app();d.snapshot.workspaces[0]!.tabs[0]!.views[0]!.extension_key=key;expect(()=>document(d)).toThrow(ProtocolError);}
  for(const id of ['', 'Upper','bad.name','x'.repeat(65)]){const d=app();d.snapshot.workspaces[0]!.tabs[0]!.views[0]!.view_id=id;expect(()=>document(d)).toThrow(ProtocolError);}
  for(const path of ['', 'relative','/path\nprivate','/'+ 'x'.repeat(4096)]){const d=app();d.snapshot.workspaces[0]!.project_dir=path;expect(()=>document(d)).toThrow(ProtocolError);}
  for(const path of ['/project','C:\\project','\\\\host\\share']){const d=app();d.snapshot.workspaces[0]!.project_dir=path;expect(document(d)).toEqual(d);}
 });
 it('rejects a view anchor that is not an actual pane in the same tab',()=>{const d=app();d.snapshot.workspaces[0]!.tabs[0]!.views[0]!.pane_id=R;expect(()=>document(d)).toThrow(ProtocolError);});
 it('checks the per-tab view budget independently of document bytes',()=>{const d=app(),t=d.snapshot.workspaces[0]!.tabs[0]!,v=t.views[0]!;t.views=Array.from({length:8},()=>({...v,id:crypto.randomUUID()}));expect(document(d)).toEqual(d);t.views.push({...v,id:crypto.randomUUID()});expect(()=>document(d)).toThrow(ProtocolError);});
});
