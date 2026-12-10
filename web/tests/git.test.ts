import {describe,it,expect} from 'vitest';
import {gitChanges,gitDiff,gitHistory,gitGraph,gitJSON,gitRequest} from '../src/git';
import {uuid} from '../src/protocol';
const workspace=uuid('0452ef55-ed70-4f22-9fd7-0c2b457f8f2e'), id='a'.repeat(40);
const base={version:1,workspace_id:workspace};
describe('Git contracts',()=>{
 it('validates the graph wire envelope and preserves its lines',()=>{
  const graph=`* ${id} subject (HEAD -> main)\n|\\\n| * ${'b'.repeat(40)} branch\n`;
  expect(gitGraph({...base,status:'graph',text:graph,truncated:false},workspace).text).toBe(graph);
  expect(gitGraph({...base,status:'not_repository',text:'',truncated:false},workspace).status).toBe('not_repository');
  expect(()=>gitGraph({...base,status:'not_repository',text:'x',truncated:false},workspace)).toThrow();
  expect(()=>gitGraph({...base,status:'graph',text:'\x1b',truncated:false},workspace)).toThrow();
  expect(()=>gitGraph({...base,workspace_id:'1452ef55-ed70-4f22-9fd7-0c2b457f8f2e',status:'graph',text:'',truncated:false},workspace)).toThrow();
 });
 it('preserves parents and empty versus missing history',()=>{
  expect(gitHistory({...base,status:'history',commits:[{id,parents:['b'.repeat(40)],subject:'merge',decorations:'HEAD'}],truncated:false},workspace).commits[0]?.parents).toEqual(['b'.repeat(40)]);
  expect(gitHistory({...base,status:'not_repository',commits:[],truncated:false},workspace).status).toBe('not_repository');
  expect(()=>gitHistory({...base,status:'history',commits:[],truncated:true},workspace)).toThrow();
 });
 it('retains replacement rows and untracked directories',()=>{
  expect(gitChanges({...base,status:'changes',files:[{path:'a',status:'D '},{path:'a',status:'??'},{path:'repo/',status:'??'}]},workspace).files).toHaveLength(3);
  expect(()=>gitChanges({...base,status:'changes',files:[{path:'../a',status:'??'}]},workspace)).toThrow();
 });
 it('correlates every envelope and only accepts untracked for a file',()=>{
  expect(gitDiff({...base,mode:'unstaged',status:'untracked',patch:'text'},workspace,'worktree','unstaged','a').patch).toBe('text');
  expect(()=>gitDiff({...base,mode:'staged',status:'untracked',patch:'text'},workspace,'worktree','staged','a')).toThrow();
  expect(()=>gitDiff({...base,commit_id:'b'.repeat(40),status:'diff',patch:''},workspace,'commit',id,null)).toThrow();
  expect(()=>gitHistory({...base,version:2,status:'history',commits:[],truncated:false},workspace)).toThrow();
  expect(()=>gitHistory({...base,workspace_id:'1452ef55-ed70-4f22-9fd7-0c2b457f8f2e',status:'history',commits:[],truncated:false},workspace)).toThrow();
  expect(()=>gitJSON('{"x":1,"x":2}')).toThrow();
  expect(()=>gitRequest(workspace,'repo/',undefined,'unstaged')).toThrow();
 });
});
