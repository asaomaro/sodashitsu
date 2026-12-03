import { describe,expect,it } from 'vitest';
import { LayoutPreferenceStore,decodeLayout,layoutStorageKey } from '../src/display-layout-preferences';
import { fitAxis,paneLayout,resolveFaces } from '../src/display-pane-layout';
import { displayMetadata } from '../src/displays';
import type { DisplayView } from '../src/display-client';
const P='11111111-1111-4111-8111-111111111111',R='22222222-2222-4222-8222-222222222222';
function row(name:string,id=crypto.randomUUID()):DisplayView {return {metadata:displayMetadata({pane_id:P,id,version:crypto.randomUUID(),name,owner:{scope:'pane',run_id:R},kind:'panel',format:'text',title:null,size:320,collapsed:false,expires_at_ms:null}),instance:crypto.randomUUID() as DisplayView['instance'],collapsed:false,phase:'waiting',error:null,retryable:false};}
function storage():Storage {const map=new Map<string,string>();return {get length(){return map.size;},clear(){map.clear();},getItem(k){return map.get(k)??null;},setItem(k,v){map.set(k,v);},removeItem(k){map.delete(k);},key(i){return [...map.keys()][i]??null;}};}
describe('ordinary display layout',()=>{
 it('rejects foreign formats and invalid rows and separates authors',()=>{const s=storage(),store=new LayoutPreferenceStore(s),a=row('one');store.setFace(a.metadata,{placement:'left',collapsed:true});expect(store.face(a.metadata)?.placement).toBe('left');expect(store.face({...a.metadata,owner:{scope:'pane',run_id:P}})).toBeUndefined();const raw=s.getItem(layoutStorageKey)!;expect(decodeLayout(raw).faces).toHaveLength(1);expect(decodeLayout('{"version":2}').faces).toEqual([]);const parsed=JSON.parse(raw);parsed.faces[0].updated=-1;expect(decodeLayout(JSON.stringify(parsed)).faces).toEqual([]);});
 it('merges a change with the latest stored other keys and reports storage failure',()=>{const s=storage(),a=new LayoutPreferenceStore(s),b=new LayoutPreferenceStore(s),one=row('one'),two=row('two');a.setFace(one.metadata,{collapsed:true});b.setFace(two.metadata,{placement:'top'});expect(decodeLayout(s.getItem(layoutStorageKey)).faces).toHaveLength(2);const failed=new LayoutPreferenceStore(null);failed.setFace(one.metadata,{collapsed:true});expect(failed.unsaved).toBe(true);expect(failed.face(one.metadata)?.collapsed).toBe(true);});
 it('shrinks larger first and falls back to compact with the last explicit panel',()=>{expect(fitAxis(300,300,1000,400,160)).toMatchObject({first:160,second:240});expect(fitAxis(300,300,1000,300,160)).toMatchObject({first:0,second:300,autoFirst:true});const store=new LayoutPreferenceStore(storage()),one=row('one'),two=row('two'),faces=resolveFaces([one,two],store);const compact=paneLayout(faces,390,700,[8,16],{},two.metadata.id,store);expect(compact.compact).toBe(true);expect([...compact.visible]).toEqual([two.metadata.id]);const wide=paneLayout(faces,1000,700,[8,16],{right:one.metadata.id},two.metadata.id,store);expect(wide.compact).toBe(false);expect(wide.visible.has(one.metadata.id)).toBe(true);});
});

describe('persistent layout contracts',()=>{
 it('retains the newest bounded rows with deterministic ties and rejects malformed outer data',()=>{
  const faces=Array.from({length:260},(_,i)=>({pane:P,run:R,kind:'panel',name:`face${i}`,updated:i}));
  const sides=Array.from({length:132},(_,i)=>({pane:P,run:`${i.toString(16).padStart(8,'0')}-2222-4222-8222-222222222222`,side:'left',size:200,updated:i}));
  const raw=JSON.stringify({version:1,defaults:{},faces,sides}),decoded=decodeLayout(raw);
  expect(decoded.faces).toHaveLength(256);expect(decoded.faces.some(f=>f.name==='face0')).toBe(false);
  expect(decoded.sides).toHaveLength(128);expect(decoded.sides.some(s=>s.updated===0)).toBe(false);
  for(const bad of [{version:2,defaults:{},faces:[],sides:[]},{version:1,defaults:{unknown:true},faces:[],sides:[]},{version:1,defaults:{},faces:'bad',sides:[]},{version:1,defaults:{},faces:[],sides:[],extra:1}])expect(decodeLayout(JSON.stringify(bad)).faces).toEqual([]);
  const invalid=decodeLayout(JSON.stringify({version:1,defaults:{},faces:[{...faces[0],updated:Number.MAX_SAFE_INTEGER+1},{...faces[1],collapsed:'false'}],sides:[{...sides[0],size:95}]}));expect(invalid.faces).toEqual([]);expect(invalid.sides).toEqual([]);
 });
 it('orders equal timestamps by code point at the retention boundary',()=>{
  const names=['a','_','A','-'],faces=names.map(name=>({pane:P,run:R,kind:'panel',name,updated:1}));
  const prefix=Array.from({length:253},(_,i)=>({pane:P,run:R,kind:'panel',name:`new${i}`,updated:2}));
  const result=decodeLayout(JSON.stringify({version:1,defaults:{},faces:[...faces,...prefix],sides:[]}));
  expect(result.faces).toHaveLength(256);
  expect(result.faces.filter(row=>row.updated===1).map(row=>row.name)).toEqual(['-','A','_']);
 });
 it('reuses a same author face after reload and isolates pane, run and name, with independent override priorities',()=>{
  const disk=storage(),first=new LayoutPreferenceStore(disk),one=row('one');
  first.defaults('left','bottom');const authored={...one,metadata:{...one.metadata,dock:'top' as const}};
  expect(resolveFaces([authored],first)[0]?.placement).toBe('top');first.setFace(one.metadata,{collapsed:true});
  expect(resolveFaces([authored],first)[0]).toMatchObject({placement:'top',collapsed:true});first.setFace(one.metadata,{placement:'right'});
  const reload=new LayoutPreferenceStore(disk),recreated={...authored,metadata:{...authored.metadata,id:crypto.randomUUID() as typeof P,version:crypto.randomUUID() as typeof P}};
  expect(resolveFaces([recreated],reload)[0]).toMatchObject({placement:'right',collapsed:true});
  expect(reload.face({...one.metadata,pane_id:R})).toBeUndefined();expect(reload.face({...one.metadata,owner:{scope:'pane',run_id:P}})).toBeUndefined();expect(reload.face({...one.metadata,name:'other'})).toBeUndefined();
  reload.clearFace(one.metadata);expect(resolveFaces([authored],reload)[0]).toMatchObject({placement:'top',collapsed:false});expect(resolveFaces([one],reload)[0]?.placement).toBe('left');
 });
 it('accepts another page storage update and removal and keeps volatile edits after a failed save',()=>{
  const disk=storage(),one=row('one'),a=new LayoutPreferenceStore(disk),b=new LayoutPreferenceStore(disk);a.setFace(one.metadata,{collapsed:true});b.receive(disk.getItem(layoutStorageKey));expect(b.face(one.metadata)?.collapsed).toBe(true);b.receive(null);expect(b.face(one.metadata)).toBeUndefined();
  const failed=new LayoutPreferenceStore(null);failed.setFace(one.metadata,{placement:'left'});failed.setFace(one.metadata,{collapsed:true});expect(failed.unsaved).toBe(true);expect(failed.face(one.metadata)).toMatchObject({placement:'left',collapsed:true});
 });
 it('retains an open float on wide layouts and uses compact selection at narrow width',()=>{
  const store=new LayoutPreferenceStore(storage()),one=row('float');store.setFace(one.metadata,{placement:'float',collapsed:false});const faces=resolveFaces([one],store);
  expect(paneLayout(faces,1000,700,[8,16],{},null,store).visible.has(one.metadata.id)).toBe(true);
  const compact=paneLayout(faces,390,700,[8,16],{},one.metadata.id,store);expect(compact.compact).toBe(true);expect(compact.visible.has(one.metadata.id)).toBe(true);
  expect(paneLayout(faces,1000,700,[8,16],{},null,store).visible.has(one.metadata.id)).toBe(true);
 });
 it('keeps empty panes at full height and reserves the whole band including its fixed chrome',()=>{
  const store=new LayoutPreferenceStore(storage());expect(paneLayout([],390,400,null,{},null,store).compact).toBe(false);expect(paneLayout([],390,400,null,{},null,store,false).compact).toBe(false);
  const panel=resolveFaces([row('panel')],store);expect(paneLayout(panel,900,700,null,{},null,store,false).compact).toBe(false);
  const initial=row('band'),band={...initial,metadata:displayMetadata({...initial.metadata,kind:'band',size:80})};const faces=resolveFaces([band],store);
  const tooSmall=paneLayout(faces,900,420,[8,16],{},null,store);expect(tooSmall.visible.has(band.metadata.id)).toBe(false);
  const enough=paneLayout(faces,900,600,[8,16],{},null,store);expect(enough.visible.has(band.metadata.id)).toBe(true);
 });
});
