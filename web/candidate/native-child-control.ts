import type { NativeComposition } from './native-composition';
/** The controller's internal port never passes a dotted RPC to the native transport. */
export class NativeChildControl {
  private readonly owner: ReturnType<NativeComposition['parentPromptTarget']>;
  private readonly child: ReturnType<NativeComposition['childTranscriptTarget']>;
  constructor(private readonly native:NativeComposition,private readonly pane:string,private readonly agent:string,private readonly revision:string|undefined) {
    this.owner=revision ? native.parentPromptTarget(pane,revision) : null;
    this.child=revision ? native.childTranscriptTarget(pane,agent,revision) : null;
  }
  current():boolean { return !!this.owner && this.owner.current(); }
  private before():boolean { return !!this.owner && !!this.child && this.owner.source.kind==='codex' && this.current() && this.child.before(); }
  async preview() {
    if(!this.owner || !this.child || this.owner.source.kind!=='codex' || !this.revision)return {mode:'parent-draft' as const,reason:'transport-not-connected' as const};
    return this.native.client.previewChildControl(this.owner.pane,this.agent,this.revision,()=>this.before());
  }
  async send(input:Readonly<{leaseId:string;requestId:string;text:string}>) {
    if(!this.owner || !this.child || !this.revision)throw new Error('stale child');
    return this.native.client.sendChildControl(this.owner.pane,this.agent,this.revision,input.leaseId,input.requestId,input.text,()=>this.before());
  }
}
