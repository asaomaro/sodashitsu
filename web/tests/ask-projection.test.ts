import { describe, expect, it } from 'vitest';
import { project, submission } from '../adopted/packages/web/src/ask/projection';
import type { PendingQuestion } from '../src/pane-questions';

const item=(questions:PendingQuestion['form']['questions'], extra:Partial<PendingQuestion['form']>={}):PendingQuestion=>({
  question:{id:'00000000-0000-4000-8000-000000000001',origin:{workspace_id:'00000000-0000-4000-8000-000000000002',tab_id:'00000000-0000-4000-8000-000000000003',pane_id:'00000000-0000-4000-8000-000000000004',run_id:'00000000-0000-4000-8000-000000000005',workspace_label:'w',tab_label:'t',pane_label:null}},
  form:{title:'title',questions,...extra},
});
describe('native ask projection',()=>{
  it('maps optional skip, the single comment note, and __proto__ safely',()=>{
    const p=project(item([{id:'__proto__',label:'choice',type:'single',required:false,options:[{value:'a',label:'A'}],comment:true}]));
    const id=p.ids.get('__proto__')!; expect(id).not.toBe('__proto__');expect(p.ask.spec.note).toBe(true);
    const answers:Record<string,string>=Object.create(null);answers[id]=p.skips.get('__proto__')!;
    const result=submission(p,{answers,note:'remark'},{});
    expect(Object.keys(result.answers)).toEqual([]);expect(result.comments?.['__proto__']).toBe('remark');expect(result.note).toBeUndefined();
  });
  it('does not turn blank Other into a custom answer; equal values are rejected',()=>{
    const p=project(item([{id:'x',label:'multi',type:'multi',required:false,allow_other:true,options:[{value:'a',label:'A'}]}]));
    expect(submission(p,{answers:{x:['a']},custom:['x']},{x:{checked:true,text:''}}).answers.x).toEqual(['a']);
    expect(()=>submission(p,{answers:{x:['a','a']},custom:['x']},{x:{checked:true,text:'a'}})).toThrow();
    const custom=submission(p,{answers:{x:['a','free']},custom:['x']},{x:{checked:true,text:'free'}});
    expect(custom.answers.x).toEqual(['a']);expect(custom.other?.x).toBe('free');
  });
  it('never mutates the widget array on successful or rejected Other submission',()=>{
    const p=project(item([{id:'x',label:'multi',type:'multi',required:false,allow_other:true,options:[{value:'a',label:'A'}]}]));
    const values=Object.freeze(['a','free']);
    const body={answers:{x:values as unknown as string[]}};
    expect(submission(p,body,{x:{checked:true,text:'free'}}).answers.x).toEqual(['a']);
    expect(values).toEqual(['a','free']);
    const duplicate=Object.freeze(['a','a']);
    expect(()=>submission(p,{answers:{x:duplicate as unknown as string[]}},{x:{checked:true,text:'a'}})).toThrow();
    expect(duplicate).toEqual(['a','a']);
  });
});
