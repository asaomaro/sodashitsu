/** Serializes candidate lookups and invalidates older requests. */
export class LatestFileLookup {
  private pending: Promise<void> = Promise.resolve();
  private controller: AbortController | null = null;
  private revision = 0;
  invalidate(): void { this.revision++; this.controller?.abort(); }
  async run<T>(work:(signal:AbortSignal, current:()=>boolean)=>Promise<T>):Promise<T|undefined> {
    this.invalidate(); const revision=this.revision, controller=new AbortController();this.controller=controller;
    const previous=this.pending;let finish!:()=>void;this.pending=new Promise(resolve=>{finish=resolve;});
    const current=()=>revision===this.revision&&!controller.signal.aborted;
    try {await previous;if(!current())return undefined;const result=await work(controller.signal,current);return current()?result:undefined;}
    finally {if(this.controller===controller)this.controller=null;finish();}
  }
}

/** Deliver only the latest xterm provider response, including failures. */
export class LatestProviderResponses {
  private revision=0;
  invalidate():void { this.revision++; }
  provide<T>(callback:(value:T|undefined)=>void, work:()=>Promise<T|undefined>):void {
    const revision=++this.revision;
    void Promise.resolve().then(work).then(value=>{if(revision===this.revision)callback(value);},()=>{if(revision===this.revision)callback(undefined);});
  }
}
