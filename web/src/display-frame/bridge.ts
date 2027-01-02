import { action, bootstrap, exactJSON, exactJSONSupported, parentMessage, type Action, type Bootstrap, type ChildMessage, type Mode, type ParentMessage } from './protocol';
import { uuid } from '../protocol';

export interface BridgeHandlers {
  render(message: Extract<ParentMessage, { type: 'render' }>): void;
  data(value: unknown): void;
  viewportState?(maximized:boolean,reason?:'user-action-required'):void;
  componentError?(slot:number,error:'pane_not_available'):void;
  theme(value:import('./protocol').Appearance):void;
  close(): void;
  prefixState?(pending:boolean,request_id:number):void;
  prefixUpdate?(prefix:import('./protocol').PrefixChord):void;
  agentPickResult?(request_id:number,selection:import('./protocol').AgentPickerSelection|null):void;
  agentModelsResult?(request_id:number,catalog:import('./protocol').AgentModelsCatalog):void;
}
/** Isolated child endpoint. No author body or credentials cross the public window channel. */
export function connectBridge(window: Window, expectedMode: Mode, handlers: BridgeHandlers) {
  const nonce = uuid(window.location.hash.slice(1));
  const origin = new URL(window.location.href).origin;
  if (!/^https?:$/.test(new URL(origin).protocol) || window.parent === window) throw new Error('invalid frame parent');
  const parent = window.parent;
  const add = window.addEventListener.bind(window), remove = window.removeEventListener.bind(window);
  const hello: Bootstrap = { type: 'soda.display.hello', protocol: 1, mode: expectedMode, nonce };
  let port: MessagePort | null = null, send: ((message: ChildMessage) => void) | null = null;
  let closed = false, rendered = false, direct = false, terminal=false, nextPrefixId=0, nextAgentReqId=0;
  const close = () => {
    if (closed) return;
    closed = true; remove('message', bind);
    if (port) { port.onmessage = null; port.onmessageerror = null; port.close(); }
    port = null; send = null; handlers.close();
  };
  const fail = (reason: 'render_failed' | 'unsupported' = 'render_failed') => {
    if (closed) return;
    send?.({ type: 'failed', reason }); close();
  };
  const bind = (event: MessageEvent) => {
    if (closed || port || event.source !== parent || event.origin !== origin) return;
    try { bootstrap(event.data, 'soda.display.bind', expectedMode, nonce); } catch { return; }
    if (event.ports.length !== 1) return;
    port = event.ports[0]!;
    send = port.postMessage.bind(port);
    remove('message', bind);
    if (expectedMode === 'script' && !exactJSONSupported()) { fail('unsupported'); return; }
    port.onmessageerror = () => fail();
    port.onmessage = event => {
      if (closed) return;
      try {
        const message = parentMessage(event.data, expectedMode);
        switch (message.type) {
          case 'close': close(); break;
          case 'prefix-update': if(!rendered || !direct || expectedMode!=='script') throw new Error('prefix before render'); handlers.prefixUpdate?.(message.prefix); break;
          case 'prefix-state': if(!rendered || !direct || expectedMode!=='script') throw new Error('prefix before render'); handlers.prefixState?.(message.pending,message.request_id); break;
          case 'ping': send?.({ type: 'pong', id: message.id }); break;
          case 'render':
            if (rendered) throw new Error('duplicate render');
            rendered = true; direct = message.direct === true; terminal=!!message.terminal; handlers.render(message); break;
          case 'component-error': if(!rendered||!terminal||expectedMode!=='script')throw new Error('component before render');handlers.componentError?.(message.slot,message.error);break;
          case 'viewport-state': if(!rendered||expectedMode!=='script')throw new Error('viewport before render');handlers.viewportState?.(message.maximized,message.reason);break;
          case 'theme': if(!rendered)throw new Error('theme before render');handlers.theme(message.appearance);break;
          case 'data':
            if (!rendered) throw new Error('data before render');
            handlers.data(exactJSON(message.data_json)); break;
          case 'agent-pick-result':
            if (!rendered || expectedMode !== 'script') throw new Error('agent-pick-result before render');
            handlers.agentPickResult?.(message.request_id, message.selection); break;
          case 'agent-models-result':
            if (!rendered || expectedMode !== 'script') throw new Error('agent-models-result before render');
            handlers.agentModelsResult?.(message.request_id, message.catalog); break;
        }
      } catch { fail(); }
    };
    port.start(); send({ type: 'ready' });
  };
  add('message', bind);
  parent.postMessage(hello, origin);
  return {
    action(value: Omit<Action, 'type'>) {
      if (!closed && rendered) send?.(action({ type: 'action', ...value }));
    },
    escape() { if (!closed) send?.({ type: 'escape' }); },
    prefixStart():number|null {
      if(closed||!rendered||!direct||!send)return null;
      if(nextPrefixId===4294967295){fail();return null;}
      const request_id=++nextPrefixId;send({type:'prefix-start',request_id});return request_id;
    },
    prefixKey(input:import('./protocol').RelayKey):number|null {
      if(closed||!rendered||!direct||!send)return null;
      if(nextPrefixId===4294967295){fail();return null;}
      const request_id=++nextPrefixId;send({type:'prefix-key',request_id,input});return request_id;
    },
    openLink(url:string):void {if(!closed&&rendered&&expectedMode==='script')send?.({type:'open-link',url});},
    openTerminal(pane_id:string|null,mode:import('./protocol').TerminalOpenMode):boolean {if(closed||!rendered||expectedMode!=='script'||!send)return false;send({type:'open-terminal',pane_id,mode});return true;},
    setTerminalBar(items:import('./protocol').TerminalBarItem[]|null):boolean {if(closed||!rendered||expectedMode!=='script'||!send)return false;send({type:'terminal-bar',items});return true;},
    navigate(req:import('./protocol').NavigateRequest):boolean {if(closed||!rendered||expectedMode!=='script'||!send)return false;send({type:'navigate',...req});return true;},
    agentPick(opts:{title?:string;kind?:string;model?:string;effort?:string;allow_unset?:boolean}):number|null {
      if(closed||!rendered||expectedMode!=='script'||!send)return null;
      if(nextAgentReqId===4294967295)return null;
      const request_id=++nextAgentReqId;
      send({type:'agent-pick',request_id,...opts});
      return request_id;
    },
    agentModels(kind:string,refresh?:boolean):number|null {
      if(closed||!rendered||expectedMode!=='script'||!send)return null;
      if(nextAgentReqId===4294967295)return null;
      const request_id=++nextAgentReqId;
      send({type:'agent-models',request_id,kind,...(refresh!==undefined?{refresh}:{})});
      return request_id;
    },
    terminalMount(slot:number,pane_id:string,interactive:boolean):boolean {if(closed||!rendered||!terminal||!send)return false;send({type:'terminal-mount',slot,pane_id,interactive});return true;},
    terminalGeometry(slot:number,rect:import('./protocol').ComponentRect,clip:import('./protocol').ComponentRect):void {if(!closed&&rendered&&terminal)send?.({type:'terminal-geometry',slot,rect,clip});},
    terminalUnmount(slot:number):void {if(!closed&&rendered&&terminal)send?.({type:'terminal-unmount',slot});},
    viewportMaximize(maximized:boolean):boolean {if(closed||!rendered||expectedMode!=='script'||!send)return false;send({type:'viewport-maximize',maximized});return true;},
    directActivity(){if(!closed&&rendered)send?.({type:'direct-activity'});},
    fail, close,
  };
}
