import type { ConnectionPort } from '@sodashitsu/client-core';
import { errorCodeOf } from '@sodashitsu/client-core';
import type { DirectTerminal as Terminal } from '../../../../../src/direct-terminal';
import { NativeDisplay } from '../../../../../src/terminal';
import type { Snapshot } from '../../../../../src/protocol';
import { installPopupInput } from '../../../../../candidate/native-popup-input';

export interface PopupTerminalLike {
  write(data: string | Uint8Array): void;
  resize(cols: number, rows: number): void;
  onData(listener: (data: string) => void): { dispose(): void };
}
type NativePopupPort = ConnectionPort & {
  attachCustomPopup(pane: string, run: string, current: () => boolean, render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>): Promise<{input: (bytes: Uint8Array) => void; release: () => void}>;
};
export type PopupStartResult = {ok:true; popupId:string} | {ok:false; code:string|null} | {ok:false; abandoned:true};

/** One connection-owned popup; launch identity exists before the run request. */
export class CommandPopupSession {
  private state: 'idle'|'starting'|'open'|'closed' = 'idle';
  private abandoned = false;
  private closeRequested = false;
  private readonly launchId = crypto.randomUUID();
  private release: (() => void) | null = null;
  private stopInput: (() => void) | null = null;
  private display: NativeDisplay | null = null;
  private painted: Snapshot | null = null;
  constructor(private readonly deps: {conn:ConnectionPort; registry: unknown; term:PopupTerminalLike; scrollbackLines?:number}) {}
  get id(): string | null { return this.state === 'idle' ? null : this.launchId; }
  get isOpen(): boolean { return this.state === 'open'; }
  async start(commandId:string, paneId:string, cols:number, rows:number):Promise<PopupStartResult> {
    if (this.state !== 'idle') return {ok:false,code:null};
    this.state = 'starting';
    try {
      const result = await this.deps.conn.request('command.run', {commandId,paneId,cols,rows,launchId:this.launchId});
      if (this.abandoned) {
        if (this.closeRequested && result.type === 'popup' && result.launchId === this.launchId)
          void this.deps.conn.request('command.popup_close',{popupId:this.launchId}).catch(() => undefined);
        return {ok:false,abandoned:true};
      }
      if (result.type !== 'popup' || result.launchId !== this.launchId) { this.state='closed'; return {ok:false,code:null}; }
      const display = new NativeDisplay(this.deps.term as Terminal, this.deps.scrollbackLines ?? 1000);
      this.display = display;
      const current = () => !this.abandoned && (this.state === 'starting' || this.state === 'open');
      const attached = await (this.deps.conn as NativePopupPort).attachCustomPopup(result.popupId,result.runId,current,async (snapshot,live) => {
        if (!current() || !live()) return false;
        await display.apply(snapshot);
        if (!current() || !live()) return false;
        this.painted = snapshot;
        return true;
      });
      if (!current()) { attached.release(); display.dispose(); return {ok:false,abandoned:true}; }
      this.release = attached.release;
      this.stopInput = installPopupInput(this.deps.term as Terminal,() => current() ? this.painted : null,current,attached.input);
      this.state='open'; return {ok:true,popupId:this.launchId};
    } catch (error) {
      if (!this.abandoned) void this.deps.conn.request('command.popup_close',{popupId:this.launchId}).catch(() => undefined);
      this.teardown(); return this.abandoned ? {ok:false,abandoned:true} : {ok:false,code:errorCodeOf(error)};
    }
  }
  close():void {
    if (this.state !== 'starting' && this.state !== 'open') return;
    this.abandoned = true; this.closeRequested = true; this.teardown();
    void this.deps.conn.request('command.popup_close',{popupId:this.launchId}).catch(() => undefined);
  }
  closeLocal():void { this.abandoned = true; this.closeRequested = false; this.teardown(); }
  private teardown():void {
    this.state='closed'; this.stopInput?.(); this.stopInput=null;
    this.release?.(); this.release=null; this.display?.dispose(); this.display=null; this.painted=null;
  }
}
