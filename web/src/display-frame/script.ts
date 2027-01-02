import { themeRenderer } from './theme';
import {terminalComponents} from './terminal-component';
import { action, CONTENT_BYTES, type ParentMessage } from './protocol';
import { text, ProtocolError } from '../protocol';
import type { connectBridge } from './bridge';

type Bridge = Pick<ReturnType<typeof connectBridge>, 'action' | 'escape' | 'fail' | 'prefixStart' | 'prefixKey' | 'directActivity' | 'viewportMaximize' | 'terminalMount' | 'terminalGeometry' | 'terminalUnmount' | 'openLink' | 'openTerminal' | 'setTerminalBar' | 'navigate' | 'agentPick' | 'agentModels'>;
/** Same realm as the author, deliberately not an authorization boundary or an OS sandbox. */
export function mountScript(window: Window & typeof globalThis, root: HTMLElement, bridge: Bridge) {
  const theme = themeRenderer(window);
  const add = window.addEventListener.bind(window), remove = window.removeEventListener.bind(window);
  const apply = Reflect.apply.bind(Reflect);
  const dispatch = window.dispatchEvent.bind(window), Message = window.MessageEvent;
  const replaceChildren = window.Element.prototype.replaceChildren;
  const replaceChild = window.Node.prototype.replaceChild;
  const createElement = window.document.createElement.bind(window.document);
  const getter=(name:string)=>Object.getOwnPropertyDescriptor(window.KeyboardEvent.prototype,name)?.get;
  const keyGetter=getter('key'),codeGetter=getter('code'),ctrlGetter=getter('ctrlKey'),altGetter=getter('altKey'),shiftGetter=getter('shiftKey'),metaGetter=getter('metaKey'),composeGetter=getter('isComposing'),keyCodeGetter=getter('keyCode');
  const document=window.document,addDocument=document.addEventListener.bind(document),removeDocument=document.removeEventListener.bind(document);
  const targetGetter=Object.getOwnPropertyDescriptor(window.Event.prototype,'target')?.get;
  const closest=window.Element.prototype.closest,attribute=window.Element.prototype.getAttribute;
  const webLink=RegExp.prototype.test.bind(/^https?:\/\//i);
  const prevent=window.Event.prototype.preventDefault,stop=window.Event.prototype.stopImmediatePropagation;
  const lower=String.prototype.toLowerCase;
  const setTimer=window.setTimeout.bind(window),clearTimer=window.clearTimeout.bind(window);
  let rendered = false, closed = false, direct=false, pending=false, timer:number|null=null;
  let viewportSupported=false,terminalSupported=false,terminalInput=false;
  const own=Object.defineProperty,make=Object.create,freeze=Object.freeze;
  const listeners:Record<number,(message:unknown)=>void>=make(null);let listenerCount=0;
  const pendingPicks:Record<number,(value:import('./protocol').AgentPickerSelection|null)=>void>=make(null);
  const pendingModels:Record<number,(value:import('./protocol').AgentModelsCatalog)=>void>=make(null);
  const notify=(message:unknown)=>{const count=listenerCount;for(let i=0;i<count;i++){const listener=listeners[i];if(typeof listener==='function')try{apply(listener,undefined,[message]);}catch{/* listener isolation */}}};
  const terminals=terminalComponents(window,bridge,notify);
  let latestRequest:number|null=null, awaitingKeyReply=false;
  let chord:import('./protocol').PrefixChord|undefined;
  const read=(get:(()=>unknown)|undefined,event:KeyboardEvent):unknown=>get ? apply(get,event,[]) : undefined;
  const clear=()=>{pending=false;latestRequest=null;awaitingKeyReply=false;if(timer!==null){clearTimer(timer);timer=null;}};
  const arm=()=>{clear();pending=true;timer=setTimer(()=>{pending=false;latestRequest=null;awaitingKeyReply=false;timer=null;},3000);};
  const swallow=(event:KeyboardEvent)=>{apply(prevent,event,[]);apply(stop,event,[]);};
  const escape = (event: KeyboardEvent) => {
    if (closed || !event.isTrusted || read(composeGetter,event) || read(keyCodeGetter,event)===229) return;
    const key=read(keyGetter,event);if(typeof key!=='string')return;
    if(!direct){if(key==='Escape'){swallow(event);bridge.escape();}return;}
    const matches=!!chord && apply(lower,key,[])===apply(lower,chord.key,[]) && !!read(ctrlGetter,event)===chord.ctrl && !!read(altGetter,event)===chord.alt && !!read(shiftGetter,event)===chord.shift && !!read(metaGetter,event)===chord.meta;
    // A new chord after an already-sent key must not be merged into the
    // previous pending cycle merely because its reply is still in flight.
    if(matches&&(!pending||awaitingKeyReply)){
      swallow(event);arm();latestRequest=bridge.prefixStart();if(latestRequest===null)clear();return;
    }
    if(pending){
      if(['Shift','Control','Alt','Meta','AltGraph','CapsLock','OS'].includes(key))return;
      const code=read(codeGetter,event);swallow(event);arm();
      latestRequest=bridge.prefixKey({key,code:typeof code==='string'?code:'',ctrl:!!read(ctrlGetter,event),alt:!!read(altGetter,event),shift:!!read(shiftGetter,event),meta:!!read(metaGetter,event)});
      awaitingKeyReply=latestRequest!==null;if(latestRequest===null)clear();return;
    }
  };
  const link=(event:Event)=>{
    if(closed||!rendered||!event.isTrusted||!targetGetter)return;
    try {
      const target=apply(targetGetter,event,[]),anchor=apply(closest,target,['a[href]']) as Element|null;
      if(!anchor)return;const href=apply(attribute,anchor,['href']);
      if(typeof href!=='string'||href.length>2048||!webLink(href))return;
      apply(prevent,event,[]);bridge.openLink(href);
    }catch{/* Non-elements and invalid author DOM never affect the frame. */}
  };
  const activity=(event:Event)=>{if(!closed&&direct&&event.isTrusted)bridge.directActivity();};
  const blur=()=>clear();
  const error = () => { if (!closed) bridge.fail(); };
  // Register before any author markup/script. No function/host object is put on an event.
  addDocument('click',link,true);
  add('keydown', escape, true); add('pointerdown',activity,true); add('blur',blur); add('error', error); add('unhandledrejection', error);
  const api = Object.freeze({
    get theme(){return theme.snapshot();},
    get components(){return freeze(terminalSupported?['terminal']:[]);},
    get features(){const value=make(null);own(value,'terminalInput',{value:terminalInput,enumerable:true});own(value,'viewportMaximize',{value:viewportSupported,enumerable:true});own(value,'openTerminal',{value:true,enumerable:true});own(value,'terminalBar',{value:true,enumerable:true});own(value,'pickAgent',{value:true,enumerable:true});own(value,'agentModels',{value:true,enumerable:true});own(value,'openFile',{value:true,enumerable:true});own(value,'openGit',{value:true,enumerable:true});own(value,'openBoard',{value:true,enumerable:true});own(value,'openTasks',{value:true,enumerable:true});return freeze(value);},
    mount(kind:unknown,element:unknown,options:unknown){return terminals.mount(kind,element,options);},
    maximize(value:unknown){return typeof value==='boolean'&&viewportSupported&&!closed&&rendered&&bridge.viewportMaximize(value);},
    openTerminal(paneId?:unknown,options?:unknown):boolean {
      if (closed || !rendered) return false;
      const id = paneId === undefined || paneId === null || paneId === '' ? null : typeof paneId === 'string' ? paneId : null;
      if (paneId !== undefined && paneId !== null && paneId !== '' && typeof paneId !== 'string') return false;
      const rawMode = options && typeof options === 'object' ? (options as { mode?: unknown }).mode : undefined;
      const mode = rawMode === undefined ? 'split' : rawMode === 'split' || rawMode === 'terminal' || rawMode === 'app' ? rawMode : null;
      if (!mode) return false;
      return bridge.openTerminal(id, mode);
    },
    setTerminalBar(items:unknown):boolean {
      if (closed || !rendered) return false;
      if (items === null) return bridge.setTerminalBar(null);
      if (!Array.isArray(items) || items.length > 32) return false;
      const normalized: Array<{ paneId: string; label: string; role?: string }> = [];
      for (const raw of items) {
        if (!raw || typeof raw !== 'object') return false;
        const r = raw as { paneId?: unknown; label?: unknown; role?: unknown };
        if (typeof r.paneId !== 'string' || typeof r.label !== 'string' || !r.label.trim()) return false;
        if (r.role !== undefined && typeof r.role !== 'string') return false;
        normalized.push(r.role !== undefined ? { paneId: r.paneId, label: r.label.slice(0, 80), role: r.role.slice(0, 32) } : { paneId: r.paneId, label: r.label.slice(0, 80) });
      }
      return bridge.setTerminalBar(normalized);
    },
    openFile(path?:unknown):boolean {
      if (closed || !rendered) return false;
      if (path !== undefined && path !== null && typeof path !== 'string') return false;
      const clean = typeof path === 'string' && path.trim() ? path.trim().slice(0, 1024) : undefined;
      return bridge.navigate({ target: 'files', ...(clean ? { path: clean } : {}) });
    },
    openGit(subView?:unknown):boolean {
      if (closed || !rendered) return false;
      const sv = subView === 'graph' ? 'graph' : subView === 'diff' || subView === undefined ? 'diff' : null;
      if (!sv) return false;
      return bridge.navigate({ target: 'git', sub_view: sv });
    },
    openBoard():boolean {
      if (closed || !rendered) return false;
      return bridge.navigate({ target: 'board' });
    },
    openTasks():boolean {
      if (closed || !rendered) return false;
      return bridge.navigate({ target: 'tasks' });
    },
    pickAgent(options?:unknown):Promise<import('./protocol').AgentPickerSelection|null> {
      if (closed || !rendered) return Promise.resolve(null);
      const opts: { title?: string; kind?: string; model?: string; effort?: string; allow_unset?: boolean } = {};
      if (options && typeof options === 'object') {
        const o = options as Record<string, unknown>;
        if (typeof o.title === 'string' && o.title.trim()) opts.title = o.title.slice(0, 120);
        if (typeof o.kind === 'string') opts.kind = o.kind.slice(0, 32);
        if (typeof o.model === 'string') opts.model = o.model.slice(0, 128);
        if (typeof o.effort === 'string') opts.effort = o.effort.slice(0, 32);
        if (typeof o.allowUnset === 'boolean') opts.allow_unset = o.allowUnset;
      }
      const id = bridge.agentPick(opts);
      if (id === null) return Promise.resolve(null);
      return new Promise((resolve) => { pendingPicks[id] = resolve; });
    },
    getAgentModels(kind:unknown,options?:unknown):Promise<import('./protocol').AgentModelsCatalog> {
      if (closed || !rendered || typeof kind !== 'string' || !kind.trim()) {
        return Promise.resolve({ kind: typeof kind === 'string' ? kind : '', models: [], message: 'invalid_kind' });
      }
      const refresh = options && typeof options === 'object' && typeof (options as { refresh?: unknown }).refresh === 'boolean'
        ? (options as { refresh: boolean }).refresh
        : undefined;
      const cleanKind = kind.slice(0, 32);
      const id = bridge.agentModels(cleanKind, refresh);
      if (id === null) return Promise.resolve({ kind: cleanKind, models: [], message: 'unavailable' });
      return new Promise((resolve) => { pendingModels[id] = resolve; });
    },
    onMessage(listener:unknown){if(typeof listener!=='function')return ()=>{};const id=listenerCount++;own(listeners,id,{value:listener,configurable:true});return ()=>{delete listeners[id];};},
    action(name: unknown, data?: unknown): boolean {
      if (closed || !rendered) return false;
      try {
        const value = action({ type: 'action', action: name, ...(data === undefined ? {} : { data }) });
        bridge.action({ action: value.action, ...(value.data === undefined ? {} : { data: value.data }) });
        return true;
      } catch { return false; }
    },
  });
  Object.defineProperty(window, 'soda', { value: api, configurable: false, writable: false, enumerable: true });
  return {
    render(message: Extract<ParentMessage, { type: 'render' }>) {
      if (closed || rendered || message.format !== 'script-html') throw new ProtocolError();
      theme.apply(message.appearance);viewportSupported=message.viewportMaximize===true;terminalSupported=!!message.terminal;terminalInput=message.terminal?.input===true;terminals.configure(message.terminal);
      direct=message.direct===true;chord=message.prefix;
      const content = text(message.content, CONTENT_BYTES);
      const template = createElement('template');
      template.innerHTML = content;
      const scripts = Array.from(template.content.querySelectorAll('script'));
      rendered = true;
      apply(replaceChildren,root,[template.content]);
      // Scripts created by parsing a template are inert. Activate only inline scripts,
      // in document order, after the already-installed fixed bridge/API and key capture.
      for (const original of scripts) {
        if (closed) break;
        const parent = original.parentNode;
        if (!parent) continue;
        const script = createElement('script');
        const type = original.getAttribute('type');
        if (type !== null) script.setAttribute('type', type);
        // No external script loader. CSP also denies self/eval/blob script sources.
        if (!original.hasAttribute('src')) script.textContent = original.textContent;
        apply(replaceChild,parent,[script,original]);
      }
    },
    componentError(slot:number,error:'pane_not_available'){if(closed||!rendered)throw new ProtocolError();terminals.error(slot,error);},
    viewportState(maximized:boolean,reason?:'user-action-required'){if(closed||!rendered)throw new ProtocolError();notify({type:'viewport-state',maximized,...(reason?{reason}:{})});},
    theme(value:import('./protocol').Appearance){if(closed||!rendered)throw new ProtocolError();theme.apply(value);},
    prefixUpdate(value:import('./protocol').PrefixChord){if(!direct||closed)throw new ProtocolError();clear();chord=value;},
    prefixState(value:boolean,request_id:number){if(!direct||closed)throw new ProtocolError();if(latestRequest!==request_id)return;if(value){arm();latestRequest=request_id;}else clear();},
    data(value: unknown) {
      if (closed || !rendered) throw new ProtocolError();
      dispatch(new Message('message', { data: value }));notify(value);
    },
    agentPickResult(request_id: number, selection: import('./protocol').AgentPickerSelection | null) {
      const resolve = pendingPicks[request_id];
      if (resolve) { delete pendingPicks[request_id]; resolve(selection); }
    },
    agentModelsResult(request_id: number, catalog: import('./protocol').AgentModelsCatalog) {
      const resolve = pendingModels[request_id];
      if (resolve) { delete pendingModels[request_id]; resolve(catalog); }
    },
    close() {
      if (closed) return;
      closed = true;
      terminals.close();clear();removeDocument('click',link,true);remove('keydown', escape, true);remove('pointerdown',activity,true);remove('blur',blur); remove('error', error); remove('unhandledrejection', error);
      apply(replaceChildren,root,[]);
    },
  };
}
