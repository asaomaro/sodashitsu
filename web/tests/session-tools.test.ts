import { describe, expect, it } from 'vitest';
import { notes, reportRef, todos } from '../src/session-tools';
const source={kind:'codex',session_id:'session-1',report_revision:'00000000-0000-4000-8000-000000000001'} as const;
const item={id:'00000000-0000-4000-8000-000000000002',revision:1,created_at_ms:1,updated_at_ms:2,title:'hello',body:'body',tags:['tag'],group:''};
describe('session tools replies',()=>{
 it('accepts a current source and a flattened saved note',()=>{expect(notes({source,notes:[item],saved_id:item.id},source,true).saved_id).toBe(item.id);});
 it('rejects stale sources, malformed notes, and unexpected fields',()=>{expect(()=>notes({source,notes:[item]}, {...source,report_revision:'00000000-0000-4000-8000-000000000003'})).toThrow();expect(()=>notes({source,notes:[{...item,tags:['tag','tag']}]},source)).toThrow();expect(()=>notes({source,notes:[item],extra:true},source)).toThrow();expect(()=>reportRef({...source,kind:'copilot'})).toThrow();});
 it('distinguishes available empty, partial, and unavailable replies',()=>{expect(todos({source,state:'available',partial:false,items:[]},source).items).toEqual([]);expect(todos({source,state:'available',partial:true,items:[]},source).partial).toBe(true);expect(todos({source,state:'unavailable',partial:false,items:[],reason:'no_record'},source).reason).toBe('no_record');expect(()=>todos({source,state:'unavailable',partial:false,items:[],reason:null},source)).toThrow();expect(()=>todos({source,state:'available',partial:false,items:[{id:'x',text:'x',status:'pending',description:null}]},source)).toThrow();});
});
