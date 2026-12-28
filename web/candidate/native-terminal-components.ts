import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { HostPalette, Snapshot } from '../src/protocol';
import { NativeDisplay } from '../src/terminal';
import { TerminalImages } from '../src/terminal-images';

/** Per-mount renderer; ownership and input remain with the Client and frame. */
export class EmbeddedNativeRenderer {
  private display: NativeDisplay | null = null;
  private images: TerminalImages | null = null;
  private disposed = false;
  private current: () => boolean = () => false;
  private observer: ResizeObserver | null = null;
  private palette: HostPalette | null = null;
  private snapshot: Snapshot | null = null;
  private chain: Promise<void> = Promise.resolve();
  private subscriptions: {dispose():void}[] = [];
  constructor(private readonly terminal: Terminal, private readonly element: HTMLElement) {}
  paint(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
    let painted=false;
    const job=this.chain.catch(()=>{}).then(async()=>{painted=await this.paintNow(snapshot,current);});
    this.chain=job;return job.then(()=>painted);
  }
  private async paintNow(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
    if (this.disposed || !current()) return false;
    if (!this.display) {
      const display = this.display = new NativeDisplay(this.terminal, snapshot.header.limits.scrollback);
      if(this.palette)display.configurePalette(this.palette);
      const images = this.images = new TerminalImages(this.terminal,
        value => !this.disposed && this.current() && display.paintedSnapshot() === value);
      this.subscriptions = [this.terminal.onScroll(images.refresh), this.terminal.onSelectionChange(images.refresh), this.terminal.onRender(images.refresh)];
      this.observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(images.refresh);
      this.observer?.observe(this.element);
      const screen=this.element.querySelector('.xterm-screen'); if(screen)this.observer?.observe(screen);
    }
    const display = this.display;
    await display.apply(snapshot);
    if (this.disposed || !current() || this.display !== display) return false;
    this.current = current;this.snapshot=snapshot;
    const painted=display.paintedSnapshot(); if(painted)this.images?.update(painted);
    return !!painted;
  }
  latestSnapshot():Snapshot|null{return this.snapshot;}
  setPalette(palette:HostPalette):void {
    this.palette=palette;
    const job=this.chain.catch(()=>{}).then(async()=>{
      if(this.disposed||!this.display||!this.snapshot||!this.current())return;
      await this.display.setPalette(palette,this.snapshot);
      if(this.disposed||!this.current())return;
      const painted=this.display.paintedSnapshot();if(painted)this.images?.update(painted);
    });
    this.chain=job;
  }
  dispose(): void {
    if(this.disposed)return;this.disposed=true;this.observer?.disconnect();
    for(const subscription of this.subscriptions)subscription.dispose();
    this.images?.clear();this.display?.dispose();this.images=null;this.display=null;
  }
}

export interface EmbeddedTerminalHandle {
  input(bytes: Uint8Array): void;
  resize(size: {cols:number;rows:number;pixel_width:number;pixel_height:number} | null): void;
  release(): void;
}
export interface EmbeddedTerminalPort {
  open(term: Terminal, element: HTMLElement, textarea: HTMLTextAreaElement, warning: (busy:boolean)=>void, signal:AbortSignal): Promise<EmbeddedTerminalHandle>;
}

import type { Client } from '../src/client';
import type { UUID } from '../src/protocol';
type Grid = {cols:number;rows:number;pixel_width:number;pixel_height:number};
/** One capture token, serialized with release even when acquisition was in flight. */
export class EmbeddedGridLease {
  private readonly id = crypto.randomUUID();
  private size: Grid | null = null;
  private acquired = false;
  private cleanup = false;
  private busy = false;
  private blocked = false;
  private generation = 0n;
  private stopWatch: () => void;
  private dirty = false;
  private closed = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  constructor(private readonly client: Client, private readonly pane: UUID, private readonly run: UUID,
    private readonly current: () => boolean, private readonly warning: (busy:boolean)=>void) {
    this.stopWatch=client.onPaneGridChanged((p,r,g)=>{if(p===pane&&r===run&&g>this.generation){this.generation=g;this.wake();}});
  }
  resize(size: Grid | null): void {
    if(this.closed)return;
    if(!size){this.close();return;}
    if(this.size && Object.keys(size).every(k=>size[k as keyof Grid]===this.size![k as keyof Grid]))return;
    this.size=size;this.dirty=true;void this.flush();
  }
  /** Called only by the server's explicit lease-release generation, not terminal output. */
  wake(): void {if(this.closed||!this.blocked)return;this.blocked=false;this.dirty=true;void this.flush();}
  private async flush(): Promise<void> {
    if(this.closed||this.busy||this.blocked||!this.dirty||!this.size||!this.current())return;
    this.busy=true;this.dirty=false;const size=this.size, wasAcquired=this.acquired;
    try {
      // A request can be accepted even if its response is lost. Release this exact token.
      this.cleanup=true;
      const result=await this.client.paneGrid(this.pane,this.run,this.id,wasAcquired?'update':'acquire',size,()=>!this.closed&&this.current());
      const observed=this.generation;if(result.generation>this.generation)this.generation=result.generation;
      if(result.status==='acquired'||result.status==='updated'){
        this.acquired=true;this.warning(false);
        if(this.closed||!this.current()){await this.release();return;}
        if(this.timer)clearTimeout(this.timer);
        this.timer=setTimeout(()=>{this.timer=null;this.dirty=true;void this.flush();},15000);
      } else if(result.status==='busy'){if(!wasAcquired)this.cleanup=false;this.blocked=observed<=result.generation;this.warning(true);if(!this.blocked)this.dirty=true;}
      else {this.close();}
    } catch { if(!this.closed){this.warning(true);this.close();} else await this.release(); }
    finally {this.busy=false;if(this.closed)await this.release();else if(this.dirty)void this.flush();}
  }
  private async release():Promise<void>{
    if(!this.cleanup)return;this.cleanup=false;this.acquired=false;
    try{await this.client.paneGrid(this.pane,this.run,this.id,'release',undefined,()=>true);}catch{/* server expiry also releases */}
  }
  close():void {
    if(this.closed)return;this.closed=true;this.stopWatch();this.dirty=false;if(this.timer)clearTimeout(this.timer);this.timer=null;
    // A pending acquire owns its response and performs release after it resolves.
    if(!this.busy)void this.release();
  }
}
