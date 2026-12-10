import type { AskAnswerBody, AskPending, AskQuestion, AskSpec } from '@sodashitsu/protocol';
import type { PendingQuestion, QuestionSubmission } from '../../../../../src/pane-questions';
import { questionResponse } from '../../../../../src/pane-questions';

export interface OtherValue { checked: boolean; text: string }
export type OtherSnapshot = Readonly<Record<string, OtherValue>>;
export interface Projection { ask: AskPending; native: PendingQuestion; ids: Map<string,string>; rows: Map<string,Map<string,string>>; skips: Map<string,string>; commentNote: string | null }
const unsafe = (s:string) => s === '__proto__';
function fresh(used:Set<string>, prefix:string):string { let i=0, s=prefix; while(used.has(s)) s=`${prefix}${++i}`; used.add(s); return s; }
export function project(native:PendingQuestion):Projection {
  const form=native.form, ids=new Map<string,string>(), rows=new Map<string,Map<string,string>>(), skips=new Map<string,string>();
  const used=new Set(form.questions.map(q=>q.id));
  for(const q of form.questions) ids.set(q.id,unsafe(q.id)?fresh(used,'soda_question'):q.id);
  const commentNote=form.questions.length===1 && form.questions[0]!.type==='single' && !form.note && (form.questions[0]!.comment ?? form.comments ?? false) ? form.questions[0]!.id : null;
  const questions:AskQuestion[]=form.questions.map(q=>{
    const condition:Record<string,string[]>=Object.create(null);
    for(const [key,value] of Object.entries(q.show_if ?? {})) condition[ids.get(key)!]=value;
    const options=('options' in q ? q.options : []).map(o=>({ ...o }));
    if(q.type==='single'&&!q.required) {
      const values=new Set([...q.options.map(o=>o.value),...form.questions.flatMap(f=>Object.values(f.show_if??{}).flat())]);
      const skip=fresh(values,'soda_skip'); skips.set(q.id,skip); options.unshift({value:skip,label:'回答を省略'});
    }
    if(q.type==='table') {
      const values=new Set(q.rows.map(r=>r.value)), map=new Map<string,string>();
      for(const r of q.rows) map.set(r.value,unsafe(r.value)?fresh(values,'soda_row'):r.value);
      rows.set(q.id,map);
    }
    const media=native.presentation?.choices.filter(c=>c.question===q.id) ?? [];
    for(const option of options) { const m=media.find(c=>c.choice===option.value); if(m?.image!==undefined) Object.assign(option,{image:`media:${m.image}`}); if(m?.audio!==undefined) Object.assign(option,{audio:`media:${m.audio}`}); }
    return { id:ids.get(q.id)!,label:q.label,type:q.type,options,allowOther:('allow_other' in q && q.allow_other===true),required:q.required,multiline:q.type==='text',
      ...(q.help===undefined?{}:{help:q.help}), ...(q.show_if?{showIf:condition}:{}),
      ...((q.comment ?? form.comments ?? false) && q.id!==commentNote ? {} : {comment:false as const}),
      ...('default' in q && q.default!==undefined?{default:q.default}:q.type==='single'&&skips.has(q.id)?{default:skips.get(q.id)!}:{}),
      ...('preview' in q&&q.preview?{preview:q.preview}:{}), ...('thumb' in q&&q.thumb!==undefined?{thumb:q.thumb}:{}),
      ...(q.type==='edit'?{text:q.text,rows:q.rows,mono:q.mono}:{}),
      ...(q.type==='table'?{rows:q.rows.map(r=>({...r,value:rows.get(q.id)!.get(r.value)!})),rowLabel:q.row_label,pickLabel:q.pick_label}:{}) };
  });
  const spec:AskSpec={title:form.title,submit:'決定',note:!!form.note||!!commentNote,questions,...(form.intro===undefined?{}:{intro:form.intro})};
  const presentation=native.presentation;
  const ask:AskPending={askId:native.question.id,paneId:native.question.origin.pane_id,spec,
    ...(presentation?{media:presentation.media,view:presentation.views.map(v=>({title:v.title,media:v.media,kind:presentation.media[v.media]!.kind as 'text'|'image'|'markdown'|'html'})),warnings:presentation.warnings}:{})};
  return {ask,native,ids,rows,skips,commentNote};
}
export function snapshotOther(root:ShadowRoot|null, p:Projection):OtherSnapshot {
  const result:Record<string,OtherValue>=Object.create(null);
  if(!root)return result;
  for(const q of p.native.form.questions) if((q.type==='single'||q.type==='multi')&&q.allow_other) {
    const id=p.ids.get(q.id)!;
    const field=[...root.querySelectorAll<HTMLElement>('[data-ask-question]')].find(el=>el.getAttribute('data-ask-question')===id);
    const label=field?.querySelector<HTMLLabelElement>('label.opt.other');
    const pick=label?.querySelector<HTMLInputElement>('input[data-other]');
    const text=label?.querySelector<HTMLInputElement>('input[type=text]');
    result[id]={checked:pick?.checked===true,text:text?.value ?? ''};
  }
  return result;
}
export function submission(p:Projection,body:AskAnswerBody,other:OtherSnapshot):QuestionSubmission {
  const answers:QuestionSubmission['answers']=Object.create(null), comments:Record<string,string>=Object.create(null), extras:Record<string,string>=Object.create(null);
  for(const q of p.native.form.questions) {
    const id=p.ids.get(q.id)!;
    if(Object.hasOwn(body.answers,id)) {
      const original=body.answers[id]!;
      let value=Array.isArray(original)?original.slice():original;
      if(q.type==='table' && value && typeof value==='object'&&!Array.isArray(value)) {
        const mapped:Record<string,string>=Object.create(null); for(const [raw,ui] of p.rows.get(q.id)!) if(Object.hasOwn(value,ui)) mapped[raw]=value[ui]!; value=mapped;
      }
      if(value!==p.skips.get(q.id)) answers[q.id]=value;
    }
    if(body.comments && Object.hasOwn(body.comments,id)) comments[q.id]=body.comments[id]!;
    const snap=other[id], text=snap?.checked?snap.text.trim():'';
    if(text && (q.type==='single'||q.type==='multi')&&q.allow_other) {
      extras[q.id]=text;
      if(q.type==='single') delete answers[q.id];
      else if(Array.isArray(answers[q.id])) { const values=answers[q.id] as string[]; const index=values.lastIndexOf(text); if(index>=0) values.splice(index,1); }
    }
  }
  if(p.commentNote && body.note!==undefined) comments[p.commentNote]=body.note;
  const result:QuestionSubmission={answers,...(Object.keys(comments).length?{comments}:{}),...(Object.keys(extras).length?{other:extras}:{}),...(!p.commentNote&&body.note!==undefined?{note:body.note}:{})};
  questionResponse(p.native,result); return result;
}
