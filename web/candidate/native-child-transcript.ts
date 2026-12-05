import type { ReportRef } from '../src/session-tools';
import type { ConversationCursor } from '../src/agent-conversation';
import type { ChildPage } from '../src/child-transcript';
import type { NativeComposition } from './native-composition';

/** One selection, held independently of membership after its open has been accepted. */
export class NativeChildTranscript {
  private selection: string | null = null; private closed = false; private opened = false;
  private owner: ReturnType<NativeComposition['childTranscriptTarget']>;
  private connection: () => boolean;
  constructor(private readonly native: NativeComposition, pane: string, private readonly agent: string, private readonly revision: string, private readonly history?: {source:ReportRef;entryId:string}) {
    this.owner = native.childTranscriptTarget(pane,agent,revision,history?.source); this.connection = native.client.localManagementConnection();
  }
  async open(): Promise<boolean> {
    if (this.closed || this.opened || !this.owner || !this.owner.before()) return false;
    this.opened = true; const owner=this.owner;
    let selection: string;
    for (let retries=0;;retries++) {
      try {
        selection=this.history ? await this.native.client.openChildHistory('transcript',owner.pane,this.agent,this.revision,this.history.entryId,()=>!this.closed && owner.before(),this.connection) : await this.native.client.openChildTranscript(owner.pane,this.agent,this.revision,()=>!this.closed && owner.before(),this.connection);
        break;
      } catch (error) {
        const code=(error as {code?:string} | null)?.code;
        if ((code==='busy' || code==='capacity') && retries>=4 && !this.closed && this.connection() && owner.before()) this.opened=false;
        if ((code!=='busy' && code!=='capacity') || retries>=4 || this.closed || !this.connection() || !owner.before()) throw error;
        await new Promise(resolve=>setTimeout(resolve,150));
        if (this.closed || !this.connection() || !owner.before()) return false;
      }
    }
    if (this.closed || !owner.current()) { if(this.connection()) void this.native.client.closeChildTranscript(selection,this.connection).catch(()=>{}); return false; }
    this.selection=selection; return true;
  }
  async read(cursor: ConversationCursor | null): Promise<ChildPage> {
    if (!this.selection && !this.opened && !this.closed) await this.open();
    const id=this.selection, owner=this.owner;
    if(!id||this.closed||!owner||!owner.current()) throw new Error('selection retired');
    return this.native.client.readChildTranscript(id,this.agent,cursor,()=>!this.closed && owner.current());
  }
  current(): boolean { return !this.closed && !!this.owner?.current(); }
  close(): void { this.closed=true; const id=this.selection; this.selection=null; if(id&&this.connection()) void this.native.client.closeChildTranscript(id,this.connection).catch(()=>{}); }
}
