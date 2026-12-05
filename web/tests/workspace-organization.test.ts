import {describe,expect,it} from 'vitest';
import {organizationBody,organizationRejection,organizationRows,organizationSuccess,type OrganizationRequest} from '../src/workspace-organization';
import {domain,W} from './fixtures';
const G='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', H='bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb';
describe('workspace organization',()=>{
 it('validates the closed wire shape, UUIDs, labels and member budget',()=>{
  const request:OrganizationRequest={op:'rename_workspace',workspace_id:W,expected_label:'旧',expected_group_id:null,label:'新'};
  expect(JSON.parse(organizationBody(request))).toEqual(request);
  expect(()=>organizationBody({...request,extra:true} as OrganizationRequest)).toThrow();
  expect(()=>organizationBody({...request,label:'\0'})).toThrow();
  expect(()=>organizationBody({...request,label:'あ'.repeat(5462)})).toThrow();
  expect(()=>organizationBody({op:'delete_group',group_id:G,expected_label:'',expected_member_ids:[W,W]})).toThrow();
  expect(()=>organizationBody({op:'create_group',group_id:'aaaaaaaa-aaaa-4aaa-7aaa-aaaaaaaaaaaa',label:''})).toThrow();
 });
 it('binds success to operation and target and classifies only exact refusals',()=>{
  const request:OrganizationRequest={op:'create_group',group_id:G,label:'a'};
  expect(organizationSuccess({status:'ok',op:'create_group',result:'changed',target_id:G},request)).toBe('changed');
  for(const result of [{status:'ok',op:'rename_group',result:'changed',target_id:G},{status:'ok',op:'create_group',result:'unchanged',target_id:G},{status:'ok',op:'create_group',result:'changed',target_id:H},{status:'ok',op:'create_group',result:'changed',target_id:G,extra:1}])expect(()=>organizationSuccess(result,request)).toThrow();
  expect(organizationRejection(503,{status:'rejected',code:'save_failed'})).toBe('save_failed');
  expect(organizationRejection(503,{status:'outcome_unknown'})).toBeNull();
  expect(organizationRejection(409,{status:'rejected',code:'save_failed'})).toBeNull();
 });
 it('retains current workspace when folded without changing the source',()=>{
  const doc=domain(),w=doc.snapshot.workspaces[0]!;doc.snapshot.groups=[{id:G,label:'a',collapsed:true},{id:H,label:'b',collapsed:false}];w.group_id=G;
  const other={...w,id:'cccccccc-cccc-4ccc-8ccc-cccccccccccc'};doc.snapshot.workspaces.push(other);
  const rows=organizationRows(doc,W);expect(rows[0]?.workspaces.map(x=>x.id)).toEqual([W]);expect(rows[1]?.workspaces).toEqual([]);expect(doc.snapshot.workspaces).toHaveLength(2);
 });
});
