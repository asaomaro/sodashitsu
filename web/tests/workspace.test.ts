import { expect,it } from 'vitest';
import { workspaceOutcome,type WorkspaceEdit } from '../src/workspace';
import { C,P,R,T,W } from './fixtures';
const add:WorkspaceEdit={op:'add_tab',workspace_id:W,cwd:'/tmp',shell:'/bin/sh'};
const split:WorkspaceEdit={op:'split_pane',pane_id:P,direction:'right',ratio:0.5,cwd:'/tmp',shell:'/bin/sh'};
it('accepts current typed identities and exact true outcomes',()=>{
 expect(workspaceOutcome(add,{tab_id:T,pane_id:P})).toEqual({tab_id:T,pane_id:P});
 expect(workspaceOutcome(split,{pane_id:R,split_id:C})).toEqual({pane_id:R,split_id:C});
 for(const edit of [{op:'close_pane',pane_id:P},{op:'close_tab',tab_id:T,expected_pane_ids:null}] satisfies WorkspaceEdit[])expect(workspaceOutcome(edit,{closed:true})).toEqual({closed:true});
 for(const edit of [{op:'rename_pane',pane_id:P,label:null},{op:'rename_tab',tab_id:T,label:''},{op:'move_tab',tab_id:T,before_id:null},{op:'resize_split',split_id:C,ratio:0.48},{op:'zoom_pane',pane_id:P,enabled:true}] satisfies WorkspaceEdit[])expect(workspaceOutcome(edit,{updated:true})).toEqual({updated:true});
});
it('rejects missing, unknown, old identities, collisions and coerced success',()=>{
 for(const value of [{tab_id:T},{tab_id:T,pane_id:P,extra:1},{tab_id:'t-1',pane_id:P},{tab_id:P,pane_id:P},{tab_id:W,pane_id:P},{tab_id:T,pane_id:W},null])expect(()=>workspaceOutcome(add,value)).toThrow();
 for(const value of [{pane_id:P,split_id:C},{pane_id:R,split_id:P},{pane_id:R,split_id:R},{pane_id:R,split_id:'00000000-0000-0000-0000-000000000000'}])expect(()=>workspaceOutcome(split,value)).toThrow();
 for(const value of [{closed:false},{closed:1},{closed:'true'},{closed:true,extra:1},{updated:true}])expect(()=>workspaceOutcome({op:'close_pane',pane_id:P},value)).toThrow();
 for(const value of [{updated:false},{updated:'true'},{updated:true,closed:true},{closed:true}])expect(()=>workspaceOutcome({op:'rename_tab',tab_id:T,label:''},value)).toThrow();
});
