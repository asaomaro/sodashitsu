import { expect, it } from 'vitest';
import { childId, childPage, childSelection } from '../src/child-transcript';
const selection='11111111-1111-4111-8111-111111111111';
const row={version:1,selection_id:selection,agent_id:'child',status:'ok',entries:[{kind:'say',text:'hello',name:null,at:null,error:null,truncated:false}],cursor:{offset:10,revision:'a'.repeat(64)},reset:false,omitted_before:false,clipped:false,running:true,state:'unknown',reason:null};
it('validates selection, exact shape, limits and nullable fields',()=>{
  expect(childSelection({version:1,selection_id:selection})).toBe(selection);
  expect(childPage(row,selection,'child').entries[0]?.text).toBe('hello');
  expect(()=>childPage({...row,agent_id:'other'},selection,'child')).toThrow();
  expect(()=>childPage({...row,entries:[{...row.entries[0],text:'a'.repeat(4001)}]},selection,'child')).toThrow();
  expect(()=>childPage({...row,entries:[{...row.entries[0],at:'a'.repeat(65)}]},selection,'child')).toThrow();
  expect(childPage({...row,state:'working'},selection,'child').state).toBe('working');
  expect(childPage({...row,state:'idle',running:false},selection,'child').state).toBe('idle');
  expect(childPage({...row,state:'unknown',running:true},selection,'child').running).toBe(true);
  expect(()=>childPage({...row,state:'invented'},selection,'child')).toThrow();
  expect(()=>childPage({...row,cursor:null},selection,'child')).toThrow();
  expect(childPage({...row,status:'pending',entries:[],cursor:null},selection,'child').cursor).toBeNull();
});

it('accepts provider logical read IDs while rejecting paths and control characters',()=>{
  const id='workflow:child.1';
  expect(childId(id)).toBe(id);
  expect(childPage({...row,agent_id:id},selection,id).entries[0]?.text).toBe('hello');
  for(const invalid of ['child/name','../child','child\\name','child\nname','', 'a'.repeat(129)])expect(()=>childId(invalid)).toThrow();
});
