/** A single transfer's lifetime; a sent operation survives closing the dialog. */
export class PaneTransferOperation<T extends {stage:string}> {
  private value: T | undefined;
  constructor(private readonly publish:(value:T | undefined)=>void) {}
  get current():T | undefined { return this.value; }
  start(value:T):boolean {
    if(this.value && ['sending','unknown','checking','restoring'].includes(this.value.stage))return false;
    this.value=value;this.publish(value);return true;
  }
  change(expected:T, patch:Partial<T>):T | undefined {
    if(this.value!==expected)return undefined;
    const next={...expected,...patch};this.value=next;this.publish(next);return next;
  }
  /** Atomically reserves a send/verification before the first await. */
  reserve(expected:T, from:string, patch:Partial<T>):T | undefined {
    if(expected.stage!==from)return undefined;
    return this.change(expected,patch);
  }
  close():void {
    if(this.value && !['sending','unknown','checking','restoring'].includes(this.value.stage))this.clear();
  }
  clear():void { this.value=undefined;this.publish(undefined); }
}
