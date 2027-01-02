import { bootstrap, childMessage, exactJSON, parentMessage, type Action, type Format, type Mode, type ParentMessage, type PrefixChord, type RelayKey, type Appearance, type ComponentRect, type TerminalCapability, type TerminalOpenMode, type TerminalBarItem, type NavigateRequest, type AgentPickerSelection, type AgentModelsCatalog } from './protocol';

export type FrameFailure = 'render_failed' | 'unsupported' | 'navigated' | 'unresponsive';
export interface FrameCallbacks {
  ready(): void;
  action(value: Omit<Action, 'type'>): void;
  escape(): void;
  prefixStart?():boolean;
  prefixKey?(input:RelayKey):boolean;
  directActivity?():void;
  viewportMaximize?(maximized:boolean):void;
  openLink?(url:string):void;
  openTerminal?(pane_id:string|null,mode:TerminalOpenMode):void;
  terminalBar?(items:TerminalBarItem[]|null):void;
  navigate?(req:NavigateRequest):void;
  agentPick?(req:{request_id:number;title?:string;kind?:string;model?:string;effort?:string;allow_unset?:boolean}):void;
  agentModels?(req:{request_id:number;kind:string;refresh?:boolean}):void;
  terminalMount?(slot:number,pane:string,interactive:boolean):void;
  terminalGeometry?(slot:number,rect:ComponentRect,clip:ComponentRect):void;
  terminalUnmount?(slot:number):void;
  failed(reason: FrameFailure): void;
}
/** Owns one opaque window/nonce/port lifetime. The Vue consumer owns target/grant/focus. */
export class FrameHost {
  readonly element: HTMLIFrameElement;
  readonly #window: Window & typeof globalThis;
  readonly #mode: Mode;
  readonly #nonce: string;
  readonly #callbacks: FrameCallbacks;
  #loaded = false; #hello = false; #closed = false; #ready = false; #rendered = false; #visible = true;
  #port: MessagePort | null = null;
  #direct=false; #terminal:TerminalCapability|null=null; #terminalSerial=0; readonly #terminals=new Set<number>();
  #timer: number;
  #pendingPing: string | null = null;
  #lastResponse: number;
  constructor(container: HTMLElement, mode: Mode, callbacks: FrameCallbacks) {
    this.#window = container.ownerDocument.defaultView!;
    this.#mode = mode; this.#callbacks = callbacks;
    this.#nonce = this.#window.crypto.randomUUID(); this.#lastResponse = this.#window.performance.now();
    const frame = this.element = container.ownerDocument.createElement('iframe');
    frame.title = mode === 'static' ? '拡張の表示' : '拡張のスクリプト表示';
    frame.setAttribute('sandbox', mode === 'static' ? 'allow-scripts allow-forms' : 'allow-scripts');
    frame.setAttribute('allow', "camera 'none'; microphone 'none'; clipboard-read 'none'; clipboard-write 'none'; geolocation 'none'; display-capture 'none'");
    frame.referrerPolicy = 'no-referrer'; frame.tabIndex = mode === 'static' ? 0 : -1;
    frame.addEventListener('load', this.#load);
    this.#window.addEventListener('message', this.#bootstrap);
    container.ownerDocument.addEventListener('visibilitychange', this.#visibility);
    frame.src = new URL(`/display/${mode}.html#${this.#nonce}`, this.#window.location.href).href;
    this.#timer = this.#window.setInterval(this.#heartbeat, 2000);
    container.append(frame);
  }
  #load = () => {
    if (this.#closed) return;
    if (this.#loaded) { this.#fail('navigated'); return; }
    this.#loaded = true; this.#bind();
  };
  #bootstrap = (event: MessageEvent) => {
    if (this.#closed || this.#port || event.source !== this.element.contentWindow || event.origin !== 'null' || event.ports.length !== 0) return;
    try { bootstrap(event.data, 'soda.display.hello', this.#mode, this.#nonce); } catch { return; }
    this.#hello = true; this.#bind();
  };
  #bind() {
    if (this.#closed || this.#port || !this.#loaded || !this.#hello) return;
    const channel = new this.#window.MessageChannel();
    this.#port = channel.port1;
    this.#port.onmessageerror = () => this.#fail('render_failed');
    this.#port.onmessage = this.#message;
    this.#port.start();
    this.#window.removeEventListener('message', this.#bootstrap);
    try {
      this.element.contentWindow!.postMessage({ type: 'soda.display.bind', protocol: 1, mode: this.#mode, nonce: this.#nonce }, '*', [channel.port2]);
    } catch { channel.port2.close(); this.#fail('render_failed'); }
  }
  #message = (event: MessageEvent) => {
    if (this.#closed) return;
    try {
      const message = childMessage(event.data);
      switch (message.type) {
        case 'ready':
          if (this.#ready) { this.#fail('render_failed'); return; }
          this.#ready = true; this.#lastResponse = this.#window.performance.now(); this.#callbacks.ready(); break;
        case 'failed': this.#fail(message.reason); break;
        case 'pong':
          if (message.id === this.#pendingPing) { this.#pendingPing = null; this.#lastResponse = this.#window.performance.now(); }
          break;
        case 'prefix-start':
          if(!this.#rendered||!this.#direct){this.#fail('render_failed');return;}
          this.#post({type:'prefix-state',request_id:message.request_id,pending:this.#callbacks.prefixStart?.()??false});break;
        case 'prefix-key':
          if(!this.#rendered||!this.#direct){this.#fail('render_failed');return;}
          this.#post({type:'prefix-state',request_id:message.request_id,pending:this.#callbacks.prefixKey?.(message.input)??false});break;
        case 'terminal-mount':
          if(!this.#rendered||this.#mode!=='script'||!this.#terminal||message.slot<=this.#terminalSerial||this.#terminals.size>=4||(message.interactive&&!this.#terminal.input)){this.#fail('render_failed');return;}
          this.#terminalSerial=message.slot;this.#terminals.add(message.slot);this.#callbacks.terminalMount!(message.slot,message.pane_id,message.interactive);break;
        case 'terminal-geometry':
          if(!this.#rendered||!this.#terminal||!this.#terminals.has(message.slot)){this.#fail('render_failed');return;}
          this.#callbacks.terminalGeometry!(message.slot,message.rect,message.clip);break;
        case 'terminal-unmount':
          if(!this.#rendered||!this.#terminal||!this.#terminals.delete(message.slot)){this.#fail('render_failed');return;}
          this.#callbacks.terminalUnmount!(message.slot);break;
        case 'open-link':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.openLink?.(message.url);break;
        case 'open-terminal':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.openTerminal?.(message.pane_id, message.mode);break;
        case 'terminal-bar':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.terminalBar?.(message.items);break;
        case 'navigate':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.navigate?.({target:message.target,...(message.path!==undefined?{path:message.path}:{}),...(message.sub_view!==undefined?{sub_view:message.sub_view}:{})});break;
        case 'agent-pick':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.agentPick?.({request_id:message.request_id,title:message.title,kind:message.kind,model:message.model,effort:message.effort,allow_unset:message.allow_unset});break;
        case 'agent-models':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.agentModels?.({request_id:message.request_id,kind:message.kind,refresh:message.refresh});break;
        case 'viewport-maximize':
          if(!this.#rendered||this.#mode!=='script'){this.#fail('render_failed');return;}
          this.#callbacks.viewportMaximize?.(message.maximized);break;
        case 'direct-activity':
          if(!this.#rendered||!this.#direct){this.#fail('render_failed');return;}
          this.#callbacks.directActivity?.();break;
        case 'escape': if (this.#rendered) this.#callbacks.escape(); break;
        case 'action':
          if (!this.#rendered) { this.#fail('render_failed'); return; }
          this.#callbacks.action({ action: message.action, ...(message.data === undefined ? {} : { data: message.data }) }); break;
      }
    } catch { this.#fail('render_failed'); }
  };
  #heartbeat = () => {
    if (this.#closed) return;
    const now = this.#window.performance.now();
    if (!this.#visible || this.element.ownerDocument.visibilityState !== 'visible') { this.#lastResponse = now; this.#pendingPing = null; return; }
    // Internal-app mode: do not kill heavy/slow plugin frames as unresponsive (2027-01-02).
    if (this.#ready && !this.#pendingPing) {
      this.#pendingPing = this.#window.crypto.randomUUID(); this.#post({ type: 'ping', id: this.#pendingPing });
    }
  };
  #visibility = () => { this.#lastResponse = this.#window.performance.now(); this.#pendingPing = null; };
  #post(message: ParentMessage): boolean {
    if (this.#closed || !this.#port) return false;
    try { this.#port.postMessage(message); return true; } catch { this.#fail('render_failed'); return false; }
  }
  #fail(reason: FrameFailure) { if (!this.#closed) { this.close(); this.#callbacks.failed(reason); } }
  render(format: Format, content: string, appearance:Appearance, viewportMaximize:boolean, prefix?:PrefixChord, terminal?:TerminalCapability): boolean {
    if (this.#closed || !this.#ready || this.#rendered) return false;
    if(terminal && (this.#mode!=='script'||!this.#callbacks.terminalMount||!this.#callbacks.terminalGeometry||!this.#callbacks.terminalUnmount))return false;
    const message = parentMessage({ type: 'render', format, content,appearance,...(this.#mode==='script'?{viewportMaximize}:{}),...(terminal?{terminal}:{}),...(prefix?{direct:true,prefix}:{}) }, this.#mode);
    this.#terminal=terminal?{input:terminal.input}:null;this.#direct=!!prefix;this.#rendered = true; return this.#post(message);
  }
  terminalError(slot:number):boolean {
    if(this.#closed||!this.#rendered||!this.#terminal||!this.#terminals.has(slot))return false;
    return this.#post(parentMessage({type:'component-error',slot,error:'pane_not_available'},this.#mode));
  }
  viewportState(maximized:boolean,reason?:'user-action-required'):boolean {
    if(this.#closed||!this.#rendered||this.#mode!=='script')return false;
    return this.#post(parentMessage({type:'viewport-state',maximized,...(reason?{reason}:{})},this.#mode));
  }
  updateTheme(appearance:Appearance):boolean {
    if(this.#closed||!this.#rendered)return false;
    return this.#post(parentMessage({type:'theme',appearance},this.#mode));
  }
  updatePrefix(prefix:PrefixChord):boolean {
    if(this.#closed||!this.#rendered||!this.#direct)return false;
    return this.#post(parentMessage({type:'prefix-update',prefix},this.#mode));
  }
  data(data_json: string): boolean {
    if (this.#closed || !this.#ready || !this.#rendered || this.#mode !== 'script') return false;
    const message = parentMessage({ type: 'data', data_json }, this.#mode);
    exactJSON(data_json); return this.#post(message);
  }
  agentPickResult(request_id: number, selection: AgentPickerSelection | null): boolean {
    if (this.#closed || !this.#ready || !this.#rendered || this.#mode !== 'script') return false;
    return this.#post(parentMessage({ type: 'agent-pick-result', request_id, selection }, this.#mode));
  }
  agentModelsResult(request_id: number, catalog: AgentModelsCatalog): boolean {
    if (this.#closed || !this.#ready || !this.#rendered || this.#mode !== 'script') return false;
    return this.#post(parentMessage({ type: 'agent-models-result', request_id, catalog }, this.#mode));
  }
  setVisible(visible: boolean) {
    if (this.#closed || this.#visible === visible) return;
    this.#visible = visible; this.#lastResponse = this.#window.performance.now(); this.#pendingPing = null;
  }
  close() {
    if (this.#closed) return;
    this.#closed = true;
    for(const slot of this.#terminals){try{this.#callbacks.terminalUnmount?.(slot);}catch{/* cleanup continues */}}
    this.#terminals.clear();
    this.#window.clearInterval(this.#timer); this.#window.removeEventListener('message', this.#bootstrap);
    this.element.removeEventListener('load', this.#load);
    this.element.ownerDocument.removeEventListener('visibilitychange', this.#visibility);
    if (this.#port) {
      try { this.#port.postMessage({ type: 'close' }); } catch { /* Realm may already be gone. */ }
      this.#port.onmessage = null; this.#port.onmessageerror = null; this.#port.close(); this.#port = null;
    }
    this.#pendingPing = null; this.element.remove();
  }
}
