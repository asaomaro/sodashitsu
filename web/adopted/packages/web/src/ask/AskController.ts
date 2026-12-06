import type { AskAnswerBody } from '@sodashitsu/protocol';
import type { ConnectionPort } from '@sodashitsu/client-core';
import { OperationError } from '../../../../../src/client';
import { ProtocolError } from '../../../../../src/protocol';
import type { QuestionPort } from '../../../../../src/question-screen';
import type { PendingQuestion, QuestionSummary } from '../../../../../src/pane-questions';
import type { AskEntry, useAskStore } from '../store/ask.js';
import { loadMedia } from './mediaUrl.js';
import { project, submission, type OtherSnapshot, type Projection } from './projection.js';

export interface AskControllerOptions { port:QuestionPort; store:ReturnType<typeof useAskStore>; toast(message:string):void; active?:()=>boolean }
type Held={ projection:Projection; entry:AskEntry; key:string };
type Mutation={ sent:boolean; cancel:boolean };
export type AnswerOutcome='accepted'|'retry'|'unknown'|'closed'|'pending';
const key=(s:QuestionSummary)=>[s.id,s.origin.workspace_id,s.origin.tab_id,s.origin.pane_id,s.origin.run_id].join('/');
const code=(e:unknown)=>e instanceof OperationError?e.code:e instanceof ProtocolError?'invalid_request':'unavailable';
const ended=(s:string)=>s==='not_found'||s==='run_changed';

export class AskController {
  private generation=0; private connected=false; private subscribed=false; private dirty=false; private listing=false; private hydrating=false;
  private rows:QuestionSummary[]=[]; private held=new Map<string,Held>(); private mutations=new Map<string,Mutation>(); private closedIds=new Set<string>();
  constructor(private readonly opts:AskControllerOptions) {}
  private live(g:number):boolean { return this.connected && g===this.generation && (this.opts.active?.()??true); }
  private current(row:QuestionSummary,g:number):boolean { return this.live(g)&&this.rows.some(v=>key(v)===key(row))&&!this.closedIds.has(key(row)); }
  onOpened():void { this.onClosed(); this.connected=true; const g=this.generation; void this.subscribe(g); }
  onClosed():void { this.generation++; this.connected=false; this.subscribed=false; this.dirty=false; this.listing=false; this.hydrating=false; this.rows=[]; this.held.clear(); this.closedIds.clear(); this.mutations.clear(); this.opts.store.clear(); }
  resetForMachineSwitch():void { this.onClosed(); }
  onChanged():void { if(!this.connected)return; this.dirty=true; void this.refresh(this.generation); }
  private async subscribe(g:number):Promise<void> {
    try { const rows=await this.opts.port.subscribeQuestions({current:()=>this.live(g)}); if(!this.live(g))return; this.subscribed=true; this.adopt(rows,g); await this.refresh(g); }
    catch { if(this.live(g)) this.opts.toast('質問の一覧を取得できませんでした'); }
  }
  private async refresh(g:number):Promise<void> {
    if(!this.subscribed||this.listing||!this.dirty)return; this.listing=true;
    try { while(this.live(g)&&this.dirty) { this.dirty=false; try { const rows=await this.opts.port.listQuestions({current:()=>this.live(g)}); if(!this.live(g))return; this.adopt(rows,g); } catch { if(this.live(g))this.opts.toast('質問の一覧を取得できませんでした'); } } }
    finally { if(g===this.generation)this.listing=false; }
  }
  private adopt(rows:QuestionSummary[],g:number):void {
    const keys=new Set(rows.map(key));
    for(const old of this.rows) if(!keys.has(key(old))) { this.held.delete(key(old)); this.opts.store.remove(old.id); }
    for(const closed of this.closedIds) if(!keys.has(closed)) this.closedIds.delete(closed);
    this.rows=rows;
    this.opts.store.replaceAll(rows.map(row=>this.held.get(key(row))?.entry).filter((v):v is AskEntry=>!!v));
    void this.hydrate(g);
  }
  private async hydrate(g:number):Promise<void> {
    if(this.hydrating)return; this.hydrating=true;
    try { for(;;) {
      if(!this.live(g))return;
      const row=this.rows.find(v=>!this.held.has(key(v))&&!this.closedIds.has(key(v))); if(!row)return;
      try {
        const current=()=>this.current(row,g); const pending=await this.opts.port.readQuestion(row,{current}); if(!current())continue;
        const projection=project(pending); let entry:AskEntry=projection.ask;
        if(projection.ask.media?.length) {
          const request=async (_method:string, args:{id:number;offset:number})=>{
            if(!current())throw new OperationError('stale_connection');
            const info=pending.presentation!.media[args.id]!;
            let chunk:Uint8Array;
            try { chunk=await this.opts.port.readQuestionMedia(pending,args.id,args.offset,{current}); }
            catch(e) {
              if(current() && ended(code(e))) { this.closedIds.add(key(row)); this.onChanged(); throw new OperationError('ask_closed'); }
              throw e;
            }
            if(!current())throw new OperationError('stale_connection');
            const eof=args.offset+chunk.length>=info.bytes;
            const length=eof?chunk.length:chunk.length-chunk.length%3;
            let raw=''; for(let i=0;i<length;i+=8192)raw+=String.fromCharCode(...chunk.subarray(i,Math.min(length,i+8192)));
            return {base64:btoa(raw),eof};
          };
          const resolved=await loadMedia(request as unknown as Pick<ConnectionPort,'request'>['request'],projection.ask,current);
          if(resolved===null) { if(current()) { this.closedIds.add(key(row)); this.onChanged(); } continue; }
          if(!current())continue;
          if(resolved==='view_failed') { this.closedIds.add(key(row)); this.opts.toast('成果物を読み込めませんでした'); await this.cancelPending(pending,g); continue; }
          entry={...projection.ask,resolved};
        }
        if(!current())continue;
        this.held.set(key(row),{projection,entry,key:key(row)});
        this.opts.store.replaceAll(this.rows.map(v=>this.held.get(key(v))?.entry).filter((v):v is AskEntry=>!!v));
      } catch(e) { if(!this.current(row,g))continue; this.closedIds.add(key(row)); if(ended(code(e)))this.onChanged(); else this.opts.toast('質問を読み込めませんでした'); }
    }} finally { if(g===this.generation)this.hydrating=false; }
  }
  private find(id:string):Held|undefined { return [...this.held.values()].find(v=>v.entry.askId===id); }
  private async cancelPending(p:PendingQuestion,g:number):Promise<void> {
    try { await this.opts.port.respondQuestion(p,undefined,{current:()=>this.live(g)&&this.rows.some(r=>key(r)===key(p.question))}); } catch { /* no automatic retry */ }
  }
  async answer(id:string,body:AskAnswerBody,other:OtherSnapshot,current:()=>boolean=()=>true):Promise<AnswerOutcome> {
    if(this.mutations.has(id))return 'pending'; const held=this.find(id); if(!held)return 'closed';
    let payload; try { payload=submission(held.projection,body,other); } catch { this.opts.toast('回答を確認してください'); return 'retry'; }
    const g=this.generation, state:Mutation={sent:false,cancel:false}; this.mutations.set(id,state);
    try {
      await this.opts.port.respondQuestion(held.projection.native,payload,{current:()=>this.current(held.projection.native.question,g)&&!state.cancel&&current(),sent:()=>{state.sent=true;}});
      if(this.live(g)) { this.closedIds.add(held.key); this.opts.store.remove(id); this.held.delete(held.key); } return 'accepted';
    } catch(e) {
      if(!this.live(g))return state.sent?'unknown':'closed';
      if(!state.sent && state.cancel) { this.mutations.delete(id); return await this.cancel(id); }
      const c=code(e); if(ended(c)) {this.closedIds.add(held.key);this.opts.store.remove(id);this.held.delete(held.key);this.onChanged();return 'closed';}
      if(state.sent && !(e instanceof OperationError && (c==='invalid_request' || c==='invalid_params'))) { this.opts.toast('回答の結果を確認できませんでした'); this.closedIds.add(held.key); this.opts.store.remove(id); this.held.delete(held.key); return 'unknown'; }
      this.opts.toast(state.sent?'回答を受け付けませんでした':'回答を送信できませんでした');return 'retry';
    } finally { if(this.mutations.get(id)===state)this.mutations.delete(id); }
  }
  async cancel(id:string):Promise<AnswerOutcome> {
    const running=this.mutations.get(id); if(running) {if(!running.sent)running.cancel=true;return 'pending';}
    const held=this.find(id); if(!held)return 'closed';
    const g=this.generation, state:Mutation={sent:false,cancel:false};this.mutations.set(id,state);
    try { await this.opts.port.respondQuestion(held.projection.native,undefined,{current:()=>this.current(held.projection.native.question,g),sent:()=>{state.sent=true;}}); if(this.live(g)){this.closedIds.add(held.key);this.opts.store.remove(id);this.held.delete(held.key);} return 'accepted'; }
    catch(e) { if(!this.live(g))return state.sent?'unknown':'closed'; if(ended(code(e))){this.closedIds.add(held.key);this.opts.store.remove(id);this.held.delete(held.key);this.onChanged();return 'closed';} if(state.sent && !(e instanceof OperationError && (code(e)==='invalid_request'||code(e)==='invalid_params'))){this.opts.toast('取消の結果を確認できませんでした');this.closedIds.add(held.key);this.opts.store.remove(id);this.held.delete(held.key);return 'unknown';} this.opts.toast('取消を送信できませんでした');return 'retry'; }
    finally {if(this.mutations.get(id)===state)this.mutations.delete(id);}
  }
  otherProjection(id:string):Projection|undefined { return this.find(id)?.projection; }
}
