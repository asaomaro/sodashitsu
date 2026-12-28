import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { Snapshot } from '../src/protocol';
import { kittyKey, textInput, utf8Mouse } from '../src/keyboard';

/** Input authority is the popup attachment and its last completed paint. */
export function installPopupInput(term: Terminal, painted: () => Snapshot | null, current: () => boolean, input: (bytes: Uint8Array) => void): () => void {
  const element = term.element;
  if (!element) throw new Error('popup terminal not mounted');
  const pressed = new Set<string>(), mouse = new Set<number>();
  let disposed = false, paste = false, composing = false, compositionFinishing = false, keyText: string | null = null;
  let layout: ReadonlyMap<string,string> | undefined;
  const keyboard = (navigator as Navigator & {keyboard?: {getLayoutMap: () => Promise<ReadonlyMap<string,string>>}}).keyboard;
  void keyboard?.getLayoutMap().then(value => { layout = value; }).catch(() => {});
  const modes = () => !disposed && current() && document.activeElement === term.textarea ? painted()?.header.input : undefined;
  const send = (value: string | Uint8Array) => {
    if (!modes()) return;
    try { input(typeof value === 'string' ? new TextEncoder().encode(value) : value); } catch { /* attachment retired */ }
  };
  term.attachCustomKeyEventHandler(event => {
    const mode = modes();
    if (!mode) return false;
    if (event.isComposing || event.keyCode === 229 || event.key === 'Dead' || event.key === 'Process' || event.getModifierState('AltGraph') ||
        event.metaKey && ['KeyC','KeyV','KeyA'].includes(event.code) || event.ctrlKey && event.shiftKey && ['KeyC','KeyV'].includes(event.code)) {
      if (event.type === 'keyup') pressed.delete(event.code);
      return true;
    }
    const prior = pressed.has(event.code);
    if (event.type === 'keyup') { pressed.delete(event.code); if (!prior) return true; }
    else if (event.type !== 'keydown') return true;
    const encoded = kittyKey(event, mode, layout);
    if (encoded === null) return true;
    if (event.type === 'keydown' && event.repeat && !prior) return false;
    if (event.type === 'keydown' && encoded) pressed.add(event.code);
    event.preventDefault(); event.stopPropagation(); if (encoded) send(encoded);
    return false;
  });
  const data = term.onData(value => {
    const mode = modes(); if (!mode) return;
    if (compositionFinishing) compositionFinishing = false;
    if (!composing && !/[\x00-\x1f\x7f-\x9f]/u.test(value)) keyText = value;
    send(paste || /[\x00-\x1f\x7f-\x9f]/u.test(value) ? value : textInput(value,mode));
  });
  const binary = term.onBinary(value => send(Uint8Array.from(value, char => char.charCodeAt(0) & 255)));
  const listeners: (() => void)[] = [];
  const listen = <K extends keyof HTMLElementEventMap>(name: K, fn: (event: HTMLElementEventMap[K]) => void) => {
    element.addEventListener(name, fn as EventListener, true); listeners.push(() => element.removeEventListener(name, fn as EventListener, true));
  };
  listen('paste', () => { paste = true; setTimeout(() => { paste = false; }, 0); });
  listen('keydown', () => { keyText = null; compositionFinishing = false; });
  listen('keyup', () => { keyText = null; });
  listen('compositionstart', () => { composing = true; });
  listen('compositionend', event => { composing = false; compositionFinishing = event.data.length > 0; });
  listen('input', event => {
    if (!(event instanceof InputEvent) || event.target !== term.textarea || composing || compositionFinishing || event.isComposing || event.inputType !== 'insertText' || !event.data) return;
    const mode = modes(); if (mode && event.data !== keyText) send(textInput(event.data,mode)); keyText = null;
  });
  const pointer = (event: MouseEvent | WheelEvent) => {
    const mode = modes();
    if (!mode?.mouse_utf8 || mode.mouse_sgr || !(mode.mouse_click || mode.mouse_drag || mode.mouse_motion) || event.shiftKey || event.defaultPrevented) return;
    if (event.type === 'mousemove' && !mode.mouse_motion && (!mode.mouse_drag || !event.buttons)) return;
    if (event.type === 'mouseup' && !mouse.has(event.button)) return;
    const rect = element.querySelector('.xterm-screen')?.getBoundingClientRect(); if (!rect || rect.width <= 0 || rect.height <= 0) return;
    const x = Math.floor((event.clientX-rect.left)/(rect.width/term.cols))+1, y = Math.floor((event.clientY-rect.top)/(rect.height/term.rows))+1;
    if (x < 1 || y < 1 || x > term.cols || y > term.rows) return;
    let button = event.type === 'wheel' ? ((event as WheelEvent).deltaY < 0 ? 64 : 65) : event.type === 'mouseup' ? 3 : event.type === 'mousemove' ? (event.buttons&1?0:event.buttons&4?1:event.buttons&2?2:3)+32 : event.button===1?1:event.button===2?2:0;
    button |= (event.altKey?8:0) | (event.ctrlKey?16:0);
    if (event.type === 'mousedown') mouse.add(event.button); else if (event.type === 'mouseup') mouse.delete(event.button);
    event.preventDefault(); event.stopImmediatePropagation(); send(utf8Mouse(button,x,y));
  };
  for (const name of ['mousedown','mouseup','mousemove','wheel'] as const) listen(name,pointer);
  return () => { disposed = true; pressed.clear(); mouse.clear(); data.dispose(); binary.dispose(); for (const remove of listeners) remove(); term.attachCustomKeyEventHandler(() => false); };
}
