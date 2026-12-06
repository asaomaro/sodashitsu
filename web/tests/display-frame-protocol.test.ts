import { describe, expect, it, vi } from 'vitest';
import { action, bootstrap, childMessage, CONTENT_BYTES, exactJSON, exactJSONSupported, parentMessage } from '../src/display-frame/protocol';
import { ProtocolError } from '../src/protocol';
import { connectBridge } from '../src/display-frame/bridge';

const theme = {dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''} as const;
const N = '11111111-1111-4111-8111-111111111111';
const hello = { type: 'soda.display.bind', protocol: 1, mode: 'static', nonce: N };
class Port {
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  sent: unknown[] = []; closed = false; started = false;
  postMessage(value: unknown) { this.sent.push(value); }
  start() { this.started = true; }
  close() { this.closed = true; }
  receive(data: unknown) { this.onmessage?.({ data }); }
}
function fixture(mode: 'static' | 'script' = 'static') {
  const listeners = new Set<(event: unknown) => void>(), announced: unknown[] = [];
  const parent = { postMessage: (...args: unknown[]) => announced.push(args) };
  const window = {
    location: { hash: '#' + N, href: 'https://soda.test/display/static.html#' + N }, parent,
    addEventListener: (_name: string, listener: (event: unknown) => void) => listeners.add(listener),
    removeEventListener: (_name: string, listener: (event: unknown) => void) => listeners.delete(listener),
  };
  const renders: unknown[] = [], data: unknown[] = []; let closes = 0;
  const bridge = connectBridge(window as unknown as Window, mode, {
    render: message => renders.push(message), theme: () => {}, data: value => data.push(value), close: () => closes++,
  });
  const emit = (overrides: Record<string, unknown> = {}) => {
    for (const listener of [...listeners]) listener({ source: parent, origin: 'https://soda.test', data: { ...hello, mode }, ports: [port], ...overrides });
  };
  const port = new Port();
  return { bridge, emit, port, parent, listeners, announced, renders, data, closes: () => closes };
}
describe('finite current frame protocol', () => {
  it('requires bounded typed appearance and viewport messages',()=>{
    expect(parentMessage({type:'render',format:'text',content:'',appearance:theme},'static')).toMatchObject({appearance:theme});
    expect(()=>parentMessage({type:'render',format:'text',content:''},'static')).toThrow();
    expect(()=>parentMessage({type:'theme',appearance:{...theme,vars:{'--unsafe':'red'}}},'script')).toThrow();
    expect(childMessage({type:'viewport-maximize',maximized:true})).toEqual({type:'viewport-maximize',maximized:true});
    expect(()=>childMessage({type:'viewport-maximize',maximized:'true'})).toThrow();
  });
  it('bounds terminal messages and advertises capability only on script render',()=>{
    const render={type:'render',appearance:theme,viewportMaximize:true,format:'script-html',content:'',terminal:{input:false}};
    expect(parentMessage(render,'script')).toMatchObject({terminal:{input:false}});
    expect(()=>parentMessage({...render,terminal:{input:false,extra:true}},'script')).toThrow();
    expect(()=>parentMessage({type:'render',appearance:theme,format:'text',content:'',terminal:{input:false}},'static')).toThrow();
    expect(childMessage({type:'terminal-mount',slot:1,pane_id:N,interactive:false})).toEqual({type:'terminal-mount',slot:1,pane_id:N,interactive:false});
    for(const message of [{type:'terminal-mount',slot:0,pane_id:N,interactive:false},{type:'terminal-mount',slot:1,pane_id:'bad',interactive:false},{type:'terminal-geometry',slot:1,rect:{x:0,y:0,width:-1,height:1},clip:{x:0,y:0,width:1,height:1}},{type:'terminal-geometry',slot:1,rect:{x:Infinity,y:0,width:1,height:1},clip:{x:0,y:0,width:1,height:1}},{type:'terminal-unmount',slot:1,extra:true}])expect(()=>childMessage(message)).toThrow();
    expect(parentMessage({type:'component-error',slot:1,error:'pane_not_available'},'script')).toEqual({type:'component-error',slot:1,error:'pane_not_available'});
    expect(()=>parentMessage({type:'component-error',slot:1,error:'other'},'script')).toThrow();
  });
  it('bounds open-link messages by UTF-16 code units and rejects malformed envelopes',()=>{
    expect(childMessage({type:'open-link',url:'https://example.test/界'})).toEqual({type:'open-link',url:'https://example.test/界'});
    expect(childMessage({type:'open-link',url:'界'.repeat(2048)})).toEqual({type:'open-link',url:'界'.repeat(2048)});
    for(const v of [{type:'open-link',url:'界'.repeat(2049)},{type:'open-link',url:null},{type:'open-link',url:'https://example.test',extra:true}])expect(()=>childMessage(v)).toThrow(ProtocolError);
  });
  it('checks exact bootstrap version/mode/nonce/fields', () => {
    expect(bootstrap(hello, 'soda.display.bind', 'static', N)).toEqual(hello);
    for (const patch of [{ protocol: 2 }, { mode: 'script' }, { nonce: N.toUpperCase() }, { nonce: 'x' }, { extra: true }, { type: 'soda.display.hello' }]) {
      // This fixture nonce has digits only; use a different canonical UUID for mismatch.
      const value = 'nonce' in patch && patch.nonce === N ? { ...hello, nonce: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' } : { ...hello, ...patch };
      expect(() => bootstrap(value, 'soda.display.bind', 'static', N)).toThrow(ProtocolError);
    }
  });
  it('separates render modes, content byte limits and unknown fields', () => {
    expect(parentMessage({ type: 'render', appearance:theme, format: 'text', content: 'x'.repeat(CONTENT_BYTES) }, 'static').type).toBe('render');
    for (const value of [
      { type: 'render', appearance:theme, format: 'text', content: '界'.repeat(Math.ceil(CONTENT_BYTES / 3)) },
      { type: 'render', appearance:theme, format: 'script-html', content: '' }, { type: 'render', appearance:theme, format: 'text', content: '\ud800' },
      { type: 'close', extra: true }, { type: 'data', data_json: '{}' },
    ]) expect(() => parentMessage(value, 'static')).toThrow(ProtocolError);
    expect(() => parentMessage({ type: 'render', appearance:theme, format: 'html', content: '' }, 'script')).toThrow(ProtocolError);
    expect(() => childMessage({ type: 'failed', reason: 'author message' })).toThrow(ProtocolError);
    expect(() => parentMessage({ type: 'data', data_json: ' '.repeat(65537) }, 'script')).toThrow(ProtocolError);
  });
  it('validates direct prefix envelopes only for script render',()=>{
    const prefix={key:'b',ctrl:true,alt:false,shift:false,meta:false};
    expect(parentMessage({type:'render',appearance:theme,viewportMaximize:true,format:'script-html',content:'',direct:true,prefix},'script')).toMatchObject({direct:true,prefix});
    expect(parentMessage({type:'prefix-state',request_id:1,pending:false},'script')).toEqual({type:'prefix-state',request_id:1,pending:false});
    expect(childMessage({type:'prefix-key',request_id:1,input:{key:'x',code:'KeyX',ctrl:false,alt:false,shift:false,meta:false}}).type).toBe('prefix-key');
    for(const bad of [{type:'render',appearance:theme,viewportMaximize:true,format:'text',content:'',direct:true,prefix},{type:'render',appearance:theme,viewportMaximize:true,format:'script-html',content:'',direct:true,prefix:{...prefix,extra:true}},{type:'prefix-state',request_id:1,pending:'yes'}])expect(()=>parentMessage(bad,'script')).toThrow(ProtocolError);
    expect(()=>childMessage({type:'prefix-key',request_id:1,input:{key:'x',code:'KeyX',ctrl:false,alt:false,shift:false,meta:false,extra:true}})).toThrow(ProtocolError);
    for(const request_id of [0,-1,1.5,4294967296,'1'])expect(()=>childMessage({type:'prefix-start',request_id})).toThrow(ProtocolError);
    expect(()=>parentMessage({type:'prefix-state',pending:false},'script')).toThrow(ProtocolError);
  });
  it('keeps string fields exact and bounds names/scalars/encoded bytes without coercion', () => {
    const data = JSON.parse('{"__proto__":"value","a":"界"}');
    expect(action({ type: 'action', action: 'a.b:c-d_e', data }).data?.__proto__).toBe('value');
    for (const data of [null, { a: 1 }, { '': 'x' }, { ['界'.repeat(65)]: '' }, { a: '界'.repeat(2731) }, Object.fromEntries(Array.from({ length: 65 }, (_, i) => [String(i), '']))]) {
      expect(() => action({ type: 'action', action: 'go', data })).toThrow(ProtocolError);
    }
    for (const name of ['', 'x'.repeat(65), 'a b', '日本語']) expect(() => action({ type: 'action', action: name })).toThrow(ProtocolError);
    expect(() => action({ type: 'action', action: 'go', extra: true })).toThrow(ProtocolError);
  });
  it('uses standard source-aware reviver for exact signed/unsigned 64bit and ordinary floats', () => {
    expect(exactJSONSupported()).toBe(true);
    expect(exactJSON('{"min":-9223372036854775808,"max":18446744073709551615,"safe":9007199254740991,"float":1.25,"exp":1e2}'))
      .toEqual({ min: -9223372036854775808n, max: 18446744073709551615n, safe: 9007199254740991, float: 1.25, exp: 100 });
    expect(exactJSON('['.repeat(7) + '0' + ']'.repeat(7))).toBeDefined();
    expect(exactJSON('[' + Array(4095).fill('0').join(',') + ']')).toHaveLength(4095);
  });
  it('refuses engines without source-aware reviver instead of rounding integers', async () => {
    const parse = JSON.parse;
    vi.resetModules();
    JSON.parse = (raw, reviver) => parse(raw, reviver ? (key, value) => reviver(key, value) : undefined);
    let oldEngine: typeof import('../src/display-frame/protocol');
    try { oldEngine = await import('../src/display-frame/protocol'); } finally { JSON.parse = parse; }
    expect(oldEngine.exactJSONSupported()).toBe(false);
    expect(() => oldEngine.exactJSON('18446744073709551615')).toThrow('invalid current protocol');
    expect(() => oldEngine.exactJSON('"text"')).toThrow('invalid current protocol');
    vi.resetModules();
  });
  it.each([
    '['.repeat(8) + '0' + ']'.repeat(8), '[' + Array(4096).fill('0').join(',') + ']',
    '{"a":1,"\\u0061":2}', '{"x":{"a":1,"a":2}}', '1e9999', '01', '[1,]', '"\\ud800"', '"a\nb"', ' ', '{}x',
  ])('rejects malformed/duplicate/non-finite or over-budget JSON %s', raw => expect(() => exactJSON(raw)).toThrow(ProtocolError));
});
describe('single child channel ownership', () => {
  it('announces metadata only, ignores forged sources/origins/nonces/port counts, then binds once', () => {
    const f = fixture();
    expect(f.announced).toEqual([[{ type: 'soda.display.hello', protocol: 1, mode: 'static', nonce: N }, 'https://soda.test']]);
    for (const override of [{ source: {} }, { origin: 'null' }, { origin: 'https://evil.test' }, { data: { ...hello, nonce: 'x' } }, { ports: [] }, { ports: [f.port, f.port] }]) f.emit(override);
    expect(f.port.sent).toEqual([]); expect(f.listeners.size).toBe(1);
    f.emit(); expect(f.port.sent).toEqual([{ type: 'ready' }]); expect(f.listeners.size).toBe(0);
    const stale = new Port(); f.emit({ ports: [stale] }); expect(stale.sent).toEqual([]);
    f.port.receive({ type: 'render', appearance:theme, format: 'text', content: 'hello' }); expect(f.renders).toHaveLength(1);
    f.bridge.action({ action: 'go', data: { a: 'b' } }); expect(f.port.sent.at(-1)).toEqual({ type: 'action', action: 'go', data: { a: 'b' } });
    f.port.receive({ type: 'ping', id: N }); expect(f.port.sent.at(-1)).toEqual({ type: 'pong', id: N });
    f.bridge.close(); f.bridge.close(); f.port.receive({ type: 'render', appearance:theme, format: 'text', content: 'stale' });
    f.bridge.escape(); expect(f.closes()).toBe(1); expect(f.port.closed).toBe(true); expect(f.renders).toHaveLength(1);
  });
  it('requires render before data/action and terminates duplicate render or unknown channel messages', () => {
    const f = fixture(); f.emit(); f.bridge.action({ action: 'go' }); expect(f.port.sent).toHaveLength(1);
    f.port.receive({ type: 'render', appearance:theme, format: 'text', content: 'first' });
    f.port.receive({ type: 'render', appearance:theme, format: 'text', content: 'second' });
    expect(f.renders).toHaveLength(1); expect(f.port.sent.at(-1)).toEqual({ type: 'failed', reason: 'render_failed' }); expect(f.port.closed).toBe(true);
    const g = fixture('script'); g.emit(); g.port.receive({ type: 'data', data_json: '{}' }); expect(g.port.closed).toBe(true); expect(g.data).toEqual([]);
    const h = fixture(); h.emit(); h.port.receive({ type: 'host.admin' }); expect(h.port.closed).toBe(true);
  });
  it('keeps direct messages in the current rendered script channel',()=>{
    const prefix={key:'b',ctrl:true,alt:false,shift:false,meta:false};
    const f=fixture('script');f.emit();f.port.receive({type:'render',appearance:theme,viewportMaximize:true,format:'script-html',content:'',direct:true,prefix});
    f.port.receive({type:'prefix-update',prefix:{...prefix,key:'a'}});
    f.bridge.prefixStart();expect(f.port.sent.at(-1)).toEqual({type:'prefix-start',request_id:1});
    f.bridge.close();f.bridge.directActivity();expect(f.port.closed).toBe(true);
    const ordinary=fixture('script');ordinary.emit();ordinary.port.receive({type:'render',appearance:theme,viewportMaximize:true,format:'script-html',content:''});
    ordinary.port.receive({type:'prefix-state',request_id:1,pending:true});expect(ordinary.port.closed).toBe(true);
  });
  it('delivers exact script data only through the bound current port and closes before stale delivery', () => {
    const f = fixture('script'); f.emit(); f.port.receive({ type: 'render', appearance:theme, viewportMaximize:true, format: 'script-html', content: '<b>author</b>' });
    f.port.receive({ type: 'data', data_json: '18446744073709551615' }); expect(f.data).toEqual([18446744073709551615n]);
    f.port.receive({ type: 'close' }); f.port.receive({ type: 'data', data_json: '1' }); expect(f.data).toHaveLength(1); expect(f.closes()).toBe(1);
  });
});
