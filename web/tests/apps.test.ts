import {describe,it,expect} from 'vitest';
import {appCatalog,appChange,appConfigResult,appIntent,appJSON,appKey,appMutationBody,appOperation,appOperationSettled,appParams,projectDirectory,publicOperations} from '../src/apps';
import {ProtocolError} from '../src/protocol';
import {P,R,W,T,C} from './fixtures';
import {I,V,rawAppCatalogFixture,appCatalogFixture,appSelectionFixture,rawAppOperationFixture,publicOperationsFixture} from './app-fixtures';
describe('current app values and finite native JSON',()=>{
 it('retains current declarations, actual references and native Unicode keys',()=>{
  const catalog=appCatalogFixture();expect(catalog.instances.map(v=>v.instance_id)).toEqual([I,V]);
  const value=rawAppCatalogFixture(),key='界'.repeat(680);value.candidates[0]!.selection.extension_key=key;for(const instance of value.instances)instance.extension_key=key;
  value.candidates[0]!.main.declaration.title='🙂'.repeat(80);expect(appCatalog(value).candidates[0]!.selection.extension_key).toBe(key);
  expect(appKey('x'.repeat(2048))).toHaveLength(2048);expect(()=>appKey('界'.repeat(683))).toThrow(ProtocolError);
 });
 it('rejects unknown, missing, invalid UUID and incoherent active owner/catalog fields',()=>{
  for(const patch of [{source_revision:0},{source_revision:Number.MAX_SAFE_INTEGER+1},{epoch:'old'},{alias:true},{instances:Array(129).fill(rawAppCatalogFixture().instances[0])}])expect(()=>appCatalog({...rawAppCatalogFixture(),...patch})).toThrow(ProtocolError);
  const value=rawAppCatalogFixture();value.instances[0]!.run_id=C;expect(()=>appCatalog(value)).toThrow(ProtocolError);
  value.instances[0]!.run_id=R;value.instances[0]!.active=false;expect(()=>appCatalog(value)).toThrow(ProtocolError);
  value.instances[0]!.active=true;value.instances[0]!.display_name='other';expect(()=>appCatalog(value)).toThrow(ProtocolError);
  const duplicate=rawAppCatalogFixture();duplicate.instances.push(duplicate.instances[0]!);expect(()=>appCatalog(duplicate)).toThrow(ProtocolError);
 });
 it('checks decoded duplicate keys, finite scalars, Unicode, byte/depth/node and unknown shapes',()=>{
  for(const raw of ['{"a":1,"a":2}','{"a":1,"\\u0061":2}','{"x":NaN}','{"x":1e999}','{"x":"\\ud800"}','{"x":"\n"}','{}x'])expect(()=>appJSON(raw)).toThrow(ProtocolError);
  expect(()=>appJSON('[1,2]',65536,1,4096)).toThrow(ProtocolError);expect(()=>appJSON('[1,2]',65536,8,2)).toThrow(ProtocolError);
  expect(appJSON('{}'+ ' '.repeat(65534),65536)).toEqual({});expect(()=>appJSON('{}'+' '.repeat(65535),65536)).toThrow(ProtocolError);
 });
 it('preserves current configuration changes with required nullable project',()=>{
  const selection=appSelectionFixture();for(const change of [{kind:'create',workspace_id:W,label:'App',selection},{kind:'add_view',tab_id:T,pane_id:P,view_id:'details',target:'tab',placement:'band-top',selection},{kind:'set_perspective',tab_id:T,perspective:'terminal'},{kind:'remove_view',instance_id:V},{kind:'move_view',instance_id:V,placement:'float',selection},{kind:'set_project',workspace_id:W,project_dir:null},{kind:'close_pane',pane_id:P},{kind:'close_tab',tab_id:T}])expect(appChange(change)).toEqual(change);
  expect(projectDirectory('/private/project')).toBe('/private/project');expect(projectDirectory('C:\\project')).toBe('C:\\project');expect(projectDirectory('\\\\host\\share')).toBe('\\\\host\\share');
  for(const v of ['relative','', '/x\n', 'x'.repeat(4097)])expect(()=>projectDirectory(v)).toThrow(ProtocolError);
  expect(()=>appChange({kind:'set_project',workspace_id:W})).toThrow(ProtocolError);expect(()=>appChange({kind:'remove_view',instance_id:V,owner:'forged'})).toThrow(ProtocolError);
 });
 it('keeps caller-known IDs and literal exact integers in the one native mutation body',()=>{
  const params_json='{"min":-9223372036854775808,"max":18446744073709551615,"__proto__":{"x":1}}';
  const body=appMutationBody(I,{kind:'call',extension_key:'user:app',instance_id:V,operation:'echo',params_json});
  expect(body).toContain(params_json);expect(body).toContain(`"call_id":"${I}"`);expect(body).not.toContain('18446744073709552000');
  expect(JSON.parse(appMutationBody(I,{kind:'config',expected_revision:1,change:{kind:'close_tab',tab_id:T}}))).toEqual({operation_id:I,expected_revision:1,change:{kind:'close_tab',tab_id:T}});
  expect(()=>appIntent({kind:'config',expected_revision:1,change:{kind:'close_tab',tab_id:T},owner:true})).toThrow(ProtocolError);
 });
 it('bounds raw input parameters before embedding without evaluating schema or coercing integers',()=>{
  const raw='{"x":"'+'x'.repeat(65528)+'"}';expect(appParams(raw)).toBe(raw);
  for(const raw of ['null','[]','1','{"x":1,"x":2}','{"x":"'+'x'.repeat(65529)+'"}',JSON.stringify({x:Array(4096).fill(0)})])expect(()=>appParams(raw)).toThrow(ProtocolError);
  let nested:unknown=0;for(let i=0;i<8;i++)nested={x:nested};expect(()=>appParams(JSON.stringify(nested))).toThrow(ProtocolError);
 });
 it('distinguishes actual semantic delivery and opaque author results from configuration outcomes',()=>{
  const raw=rawAppOperationFixture('call');const result_json='{"max":18446744073709551615}';
  expect(appOperation({...raw,status:'succeeded',effect:'enqueued',delivery:'enqueued',result_json},'call').result_json).toBe(result_json);
  const author=appOperation({...raw,status:'rejected',effect:'enqueued',delivery:'enqueued',error:'author_error',author_error:'入力が不正です\n'},'call');expect(appOperationSettled(author)).toBe(true);
  for(const patch of [{domain:'config'},{status:'succeeded',effect:'applied',result_json},{delivery:'unknown'},{result_json:'{"x":1,"x":2}'},{author_error:'x'.repeat(2001)}])expect(()=>appOperation({...raw,...patch},'call')).toThrow(ProtocolError);
 });
 it('keeps unsettled configuration IO unknown until a real result/error arrives',()=>{
  const raw=rawAppOperationFixture();const pending=appOperation({...raw,status:'uncertain',effect:'unknown',delivery:'unknown'},'config');expect(appOperationSettled(pending)).toBe(false);
  const result_json=JSON.stringify({outcome:null,published:true,source_revision:2});
  const settled=appOperation({...raw,status:'uncertain',effect:'applied',delivery:'unknown',cleanup_incomplete:true,error:'persistence_failed',result_json},'config');expect(appOperationSettled(settled)).toBe(true);
  expect(appConfigResult('{"outcome":{"updated":false},"published":true,"source_revision":2}').outcome).toEqual({updated:false});
  const made=JSON.stringify({outcome:{tab_id:T,pane_id:P,instance_id:I},published:true,source_revision:2});expect(appConfigResult(made).outcome).toEqual({tab_id:T,pane_id:P,instance_id:I});
  expect(()=>appConfigResult('{"outcome":null,"published":true,"source_revision":null}')).toThrow(ProtocolError);
  expect(()=>appOperation({...raw,status:'running',effect:'enqueued',delivery:'enqueued'},'config')).toThrow(ProtocolError);
 });
 it('retains bounded public schema JSON and validates definitions/target without eval',()=>{
  const value=publicOperationsFixture();expect(value.operations[0]!.input_schema_json).toContain('18446744073709551615');
  for(const patch of [{owner:'forged'},{target:{...value.target,run_id:'old'}},{operations:[...value.operations,...value.operations]},{operations:[{...value.operations[0],input_schema_json:'[]'}]},{operations:[{...value.operations[0],description:'bad\u202e'}]}])expect(()=>publicOperations({...value,...patch})).toThrow(ProtocolError);
 });
});

it('accepts only current strict builtin creation and view intents',()=>{
 const create={kind:'create_builtin',workspace_id:W,label:'開発'};
 const add={kind:'add_builtin_view',tab_id:T,pane_id:P,view_id:'files',placement:'left'};
 const move={kind:'move_builtin_view',instance_id:V,placement:'right'};
 for(const intent of [create,add,move])expect(appChange(intent)).toEqual(intent);
 for(const intent of [{...create,selection:appSelectionFixture()},{...add,target:'pane'},{...add,view_id:'unknown'},{...move,placement:'diagonal'}])expect(()=>appChange(intent)).toThrow(ProtocolError);
});
