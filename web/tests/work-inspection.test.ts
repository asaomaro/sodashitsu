import {describe,it,expect} from 'vitest';
import {ProtocolError} from '../src/protocol';
import {WORK_SMALL_BYTES,WORK_LARGE_BYTES,workBody,workCatalogue,workJSON,workRead,verifiedWorkRead,workSource,workErrorCode,type WorkRequest} from '../src/work-inspection';
import {workCatalogueFixture,workReadFixture,hash,WC,WI,WR,OTHER} from './work-fixtures';
import {W} from './fixtures';
const catalogue=()=>structuredClone(workCatalogueFixture());
describe('current readonly inspection wire',()=>{
 it('encodes only the two current requests with explicit null and literal resources',()=>{
  expect(JSON.parse(workBody({kind:'inspect',workspace_id:W,agent:'codex'}))).toEqual({workspace_id:W,kind:'codex'});
  expect(JSON.parse(workBody({kind:'read',catalogue_id:WC,item_id:WI,path:null}))).toEqual({catalogue_id:WC,item_id:WI,path:null});
  expect(JSON.parse(workBody({kind:'read',catalogue_id:WC,item_id:WI,path:'資料/a.txt'})).path).toBe('資料/a.txt');
  for(const value of [{kind:'inspect',workspace_id:W,agent:'node'},{kind:'inspect',workspace_id:W,agent:'codex',root:'/'},{kind:'read',catalogue_id:WC,item_id:WI},['inspect',W,'codex']])expect(()=>workBody(value as WorkRequest)).toThrow(ProtocolError);
 });
 it('rejects noncurrent shapes optional fields and UUIDs without coercion',()=>{
  const c=catalogue();expect(workCatalogue(c)).toEqual(c);
  for(const value of [{...c,workspace_id:'1'},{...c,catalogue_id:W},{...c,kind:{codex:null}},{...c,expires_at:0},{...c,expires_at:-0},{...c,partial:1},{...c,aliases:[]},Object.values(c)])expect(()=>workCatalogue(value)).toThrow(ProtocolError);
  const read=workReadFixture();for(const value of [{...read,path:undefined},{...read,item_id:WC},{...read,version:'A'.repeat(64)},{...read,text:'\ud800'},{...read,text:'x\0y'}])expect(()=>workRead(value)).toThrow(ProtocolError);
 });
 it('requires role/ancestor correspondence with bounded project ancestry',()=>{
  for(const role of ['user','engine','admin'])expect(workSource({role,ancestor:null})).toEqual({role,ancestor:null});
  expect(workSource({role:'project',ancestor:16})).toEqual({role:'project',ancestor:16});
  for(const value of [{role:'project',ancestor:null},{role:'user',ancestor:0},{role:'project',ancestor:17},{role:'project',ancestor:-0},{role:'unknown',ancestor:null},{role:'project'},{role:'project',ancestor:0,root:'/'}])expect(()=>workSource(value)).toThrow(ProtocolError);
 });
 it('checks scalar metadata sizes controls and the nonstandard/default flags',()=>{
  const c=catalogue(),s=c.skills[0]!;
  expect(workCatalogue({...c,skills:[{...s,name:'😀'.repeat(64),nonstandard_name:true,description:'😀'.repeat(1024)}]}).skills[0]!.name).toBe('😀'.repeat(64));
  expect(workCatalogue({...c,skills:[{...s,name:'\ufeff',nonstandard_name:true}]}).skills).toHaveLength(1);
  for(const changes of [{name:''},{name:'\u2000'},{name:'a\tb'},{name:'😀'.repeat(65),nonstandard_name:true},{description:'x'.repeat(1025)},{description:'x\u0085y'},{nonstandard_name:true},{name_default:true},{description_default:true},{name:12}])expect(()=>workCatalogue({...c,skills:[{...s,...changes}]})).toThrow(ProtocolError);
  expect(workCatalogue({...c,kind:'claude',skills:[{...s,name_default:true,description_default:true,description:'line\r\n\ttwo'}]}).skills[0]!.name_default).toBe(true);
 });
 it('rejects duplicate/crossed item ids and Claude engine/admin sources',()=>{
  const c=catalogue(),s=c.skills[0]!,r=c.rules[0]!;
  for(const value of [{...c,skills:[s,s]},{...c,skills:[{...s,id:WC}]},{...c,skills:[{...s,id:W}]},{...c,rules:[{...r,id:WI}]},{...c,kind:'claude',skills:[{...s,source:{role:'admin',ancestor:null}}]},{...c,kind:'claude',rules:[{...r,source:{role:'engine',ancestor:null}}]}])expect(()=>workCatalogue(value)).toThrow(ProtocolError);
 });
 it('keeps diagnostic completeness/count/type and global entry budgets strict',()=>{
  const c=catalogue();expect(workCatalogue({...c,partial:true,diagnostics:[{code:'limit',count:1}]}).partial).toBe(true);
  for(const value of [{...c,partial:true},{...c,diagnostics:[{code:'limit',count:1}]},{...c,partial:true,diagnostics:[{code:'limit',count:0}]},{...c,partial:true,diagnostics:[{code:'limit',count:4097}]},{...c,partial:true,diagnostics:[{code:'limit',count:1},{code:'limit',count:2}]},{...c,partial:true,diagnostics:[{code:'os-path-secret',count:1}]},{...c,duplicates:2001},{...c,skills:Array(257).fill(c.skills[0])},{...c,rules:Array(65).fill(c.rules[0])}])expect(()=>workCatalogue(value)).toThrow(ProtocolError);
 });
 it('rejects resource traversal managed names implicit self-read and oversized text',()=>{
  for(const path of ['', '/root','a/../b','a//b','a\\b','.git/config','SKILL.md',Array(65).fill('a').join('/'),'x'.repeat(4097)])expect(()=>workRead({...workReadFixture(),path})).toThrow(ProtocolError);
  expect(()=>workRead(workReadFixture('x'.repeat(512*1024+1)))).toThrow(ProtocolError);
  expect(workRead(workReadFixture('\ufeff日本語\r\n')).text).toBe('\ufeff日本語\r\n');
 });
 it('uses bounded duplicate-rejecting finite JSON for both request and reply',()=>{
  for(const raw of ['{"kind":"codex","\\u006bind":"claude"}','{"x":1e999}','{"x":"\\ud800"}','[[[[[[[0]]]]]]]'])expect(()=>workJSON(raw)).toThrow(ProtocolError);
  expect(()=>workJSON('{}'+' '.repeat(WORK_SMALL_BYTES),WORK_SMALL_BYTES)).toThrow(ProtocolError);
  expect(()=>workJSON(JSON.stringify(Array(20001).fill(0)))).toThrow(ProtocolError);
  expect(()=>workJSON('{}'+' '.repeat(WORK_LARGE_BYTES))).toThrow(ProtocolError);
 });
 it('checks actual text SHA256 without newline or BOM normalization',async()=>{
  for(const text of ['', '日本語\r\n','\ufeff日本語\n','\u0001'.repeat(512*1024)])expect((await verifiedWorkRead(workReadFixture(text))).version).toBe(hash(text));
  await expect(verifiedWorkRead({...workReadFixture(),text:'different'})).rejects.toThrow(ProtocolError);
 });
 it('returns immutable validated metadata rather than caller-owned objects',()=>{
  const c=catalogue(),parsed=workCatalogue(c);expect(Object.isFrozen(parsed)).toBe(true);expect(Object.isFrozen(parsed.skills)).toBe(true);expect(Object.isFrozen(parsed.skills[0]!.source)).toBe(true);
  expect(parsed.skills[0]).not.toBe(c.skills[0]);expect(parsed.rules[0]!.id).toBe(WR);expect(parsed.catalogue_id).not.toBe(OTHER);
 });
 it('accepts only fixed status-matched error envelopes',()=>{
  for(const [status,code,mapped] of [[401,'authentication_required','unauthorized'],[403,'origin_or_host_rejected','forbidden'],[413,'input_limit','observation_limit'],[409,'work_changed','work_changed'],[504,'work_timeout','work_timeout'],[503,'work_internal','work_internal']] as const)expect(workErrorCode(status,JSON.stringify({error:{code}}))).toBe(mapped);
  for(const [status,body] of [[200,{error:{code:'work_invalid'}}],[409,{error:{code:'file_changed'}}],[400,{error:{code:'work_changed'}}],[503,{error:{code:'private exception'}}],[400,{error:{code:'work_invalid',path:'/secret'}}]])expect(()=>workErrorCode(status as number,JSON.stringify(body))).toThrow(ProtocolError);
 });
});
