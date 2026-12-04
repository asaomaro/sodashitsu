import { ProtocolError } from './protocol';
import { paneSettled, type PaneAdd, type PaneReceipt } from './graph-pane';

/** A correlated server response, distinct from locally generated transport errors. */
export class GraphPaneRejected extends Error {
  constructor(readonly code:string) { super(code); }
}

/** The lifetime belongs to the authenticated session, not the graph dialog. */
export interface GraphPaneTransport {
  add(request:PaneAdd, current:()=>boolean, attempted:()=>void):Promise<PaneReceipt>;
  receipt(request:PaneAdd, current:()=>boolean):Promise<PaneReceipt>;
  continue(request:PaneAdd, attempt:number, current:()=>boolean, attempted:()=>void):Promise<PaneReceipt>;
}
export interface GraphPaneOperation { request:PaneAdd; receipt:PaneReceipt|null; busy:boolean; unknown:boolean; unavailable:boolean; uncertainAttempt:number|null; adding?:boolean }
export type GraphPaneAddResult = 'submitted' | 'not_submitted' | 'retired';

export function receiptAdvances(old:PaneReceipt, next:PaneReceipt):boolean {
  if (old.boot_id!==next.boot_id || old.operation_id!==next.operation_id) return false;
  const a=old.location, b=next.location;
  if (a && (!b || a.workspace_id!==b.workspace_id || a.tab_id!==b.tab_id || a.pane_id!==b.pane_id)) return false;
  if (next.attempt===old.attempt) {
    if (a?.run_id && a.run_id!==b?.run_id) return false;
    const rank=(phase:PaneReceipt['phase'])=>phase==='creating'?0:phase==='starting'?1:phase==='supervising'?2:3;
    const before=rank(old.phase), after=rank(next.phase);
    if (after<before || (after===3 && before===3 && old.phase!==next.phase)) return false;
    if (before===3 && old.reason!==next.reason) return false;
    const n=old.name_result, m=next.name_result;
    if (n && m) {
      if (n.name && n.name!==m.name) return false;
      if (n.status!=='pending' && JSON.stringify(n)!==JSON.stringify(m)) return false;
    }
    return true;
  }
  if (next.attempt<old.attempt || ['ready','rejected','unknown'].includes(old.phase)) return false;
  if (a?.run_id) {
    if (a.run_id!==b?.run_id) return false;
    const n=old.name_result, m=next.name_result;
    if (n && (!m || (n.name && n.name!==m.name) || (n.status!=='pending' && JSON.stringify(n)!==JSON.stringify(m)))) return false;
  }
  return true;
}

export class GraphPaneOperations {
  value:GraphPaneOperation|null=null;
  private generation=0;
  private addReservation:symbol|null=null;
  constructor(private transport:GraphPaneTransport, private changed:()=>void) {}
  clear():void { this.generation++; this.addReservation=null; this.value=null; this.changed(); }
  private publish():void { this.changed(); }
  private adopt(op:GraphPaneOperation, receipt:PaneReceipt, initialAdd=false):void {
    if (initialAdd && !op.receipt && receipt.attempt!==1) throw new ProtocolError();
    if (op.receipt && !receiptAdvances(op.receipt,receipt)) throw new ProtocolError();
    if (op.uncertainAttempt!==null && receipt.attempt>op.uncertainAttempt) op.uncertainAttempt=null;
    op.receipt=receipt; op.unknown=false; op.unavailable=false;
  }
  async add(request:PaneAdd, current:()=>boolean):Promise<GraphPaneAddResult> {
    if (this.addReservation || this.value?.busy) return 'not_submitted';
    const generation=this.generation, previous=this.value;
    const reservation=Symbol();
    this.addReservation=reservation;
    if(previous){previous.busy=true;previous.adding=true;this.publish();}
    const op:GraphPaneOperation={request:Object.freeze({...request}),receipt:null,busy:true,unknown:false,unavailable:false,uncertainAttempt:null};
    let attempted=false;
    try {
      const result=await this.transport.add(op.request,()=>generation===this.generation&&current(),()=>{
        attempted=true; if(generation===this.generation){this.value=op;this.publish();}
      });
      if (generation!==this.generation) return 'retired';
      if (!attempted) throw new ProtocolError();
      this.adopt(op,result,true);
    } catch {
      if (generation!==this.generation) return 'retired';
      if (attempted) { op.unknown=true; op.unavailable=true; }
      else this.value=previous;
    } finally {
      if(generation===this.generation && this.addReservation===reservation){
        this.addReservation=null;
        if(previous){previous.busy=false;previous.adding=false;}
        op.busy=false;this.publish();
      }
    }
    return attempted?'submitted':'not_submitted';
  }
  async refresh(current:()=>boolean):Promise<void> {
    const op=this.value, generation=this.generation;
    if (!op || op.busy || this.addReservation) return;
    op.busy=true; this.publish();
    try {const result=await this.transport.receipt(op.request,()=>generation===this.generation&&this.value===op&&current());
      if(generation===this.generation&&this.value===op) this.adopt(op,result);
    } catch {if(generation===this.generation&&this.value===op) op.unavailable=true;}
    finally {if(generation===this.generation&&this.value===op){op.busy=false;this.publish();}}
  }
  async continue(current:()=>boolean):Promise<void> {
    const op=this.value, old=op?.receipt, generation=this.generation;
    if (!op || !old || op.busy || this.addReservation || op.unknown || op.uncertainAttempt!==null || !paneSettled(old) || !['start_failed','supervision_failed'].includes(old.phase)) return;
    op.busy=true; let attempted=false; this.publish();
    try {const result=await this.transport.continue(op.request,old.attempt,()=>generation===this.generation&&this.value===op&&current(),()=>{attempted=true;op.uncertainAttempt=old.attempt;this.publish();});
      if(generation!==this.generation||this.value!==op)return;
      if(result.attempt<=old.attempt) throw new ProtocolError();
      this.adopt(op,result);
    } catch (error) {if(generation===this.generation&&this.value===op&&attempted){
      if(error instanceof GraphPaneRejected && (error.code==='busy'||error.code==='capacity')){op.uncertainAttempt=null;op.unknown=false;}
      else {op.unknown=true;op.unavailable=true;}
    }}
    finally {if(generation===this.generation&&this.value===op){op.busy=false;this.publish();}}
  }
}
