import { createApp, h, nextTick, ref } from 'vue';
import { DirectTerminal as Terminal } from '../src/direct-terminal';
import TerminalPane from '../src/components/TerminalPane.vue';
import { header, nativeRow } from './fixtures';
import type { Snapshot } from '../src/protocol';

const view = ref<InstanceType<typeof TerminalPane>>();
const resizable = ref(false);
const resizeEvents: {size: readonly number[]; snapshotGrid: readonly number[]}[] = [];
const app = createApp({setup: () => () => h(TerminalPane, {ref:view, enabled:true, blocked:false, resizable:resizable.value,
  onResize: (observation: {size: readonly number[]; snapshotGrid: readonly number[]}) => resizeEvents.push(observation)})});
app.mount('#app');
const original = Terminal.prototype.write;
let hold = false; const pending: (() => void)[] = [];
Terminal.prototype.write = function(data, callback) {
  return original.call(this, data, () => { if (hold) pending.push(() => callback?.()); else callback?.(); });
};
const validity = new Map<string, boolean>();
let revoked = 0;
const revoke = URL.revokeObjectURL.bind(URL);
URL.revokeObjectURL = url => { revoked++; revoke(url); };
function snapshot(id: string, graphics = true): Snapshot {
  const h = header(); h.cursor.visible = false;
  return { header:h, rows:new Map([['normal', nativeRow('normal')], ['alternate', nativeRow('alternate')]]), exit:null, error:null, reset:true,
    ...(graphics ? {graphics:{assets:new Map([[id,{id,cols:1,rows:1,data:'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg=='}]]),rows:new Map([['normal',[{image:id,column:0,length:1,x:0,y:0}]]])}} : {}) };
}
const operations = new Map<string, Promise<boolean>>();
Object.assign(window, { fixture: {
  async ready() { await nextTick(); },
  start(id:string, options:{valid?:boolean;graphics?:boolean}={}) { validity.set(id, options.valid ?? true); operations.set(id, view.value!.apply(snapshot(id,options.graphics),()=>validity.get(id) === true)); },
  result(id:string) { return operations.get(id); },
  invalidate(id:string) { validity.set(id, false); },
  hold() { hold = true; },
  release() { hold = false; pending.splice(0).forEach(callback=>callback()); },
  releaseAt(index:number) { pending.splice(index,1).forEach(callback=>callback()); },
  pending() { return pending.length; },
  tiles() { return document.querySelectorAll('.terminal-image-tile').length; },
  revoked() { return revoked; },
  async fitSameGrid() {
    const host = document.querySelector<HTMLElement>('.terminal-host')!;
    const screen = host.querySelector<HTMLElement>('.xterm-screen')!;
    const rect = screen.getBoundingClientRect();
    const padding = getComputedStyle(host);
    const gutter = host.querySelector('.scrollbar.vertical')?.getBoundingClientRect().width ?? 0;
    // Give the real component a box containing 2.5 by 1.5 measured cells.
    const width = rect.width / 2 * 2.5 + parseFloat(padding.paddingLeft) + parseFloat(padding.paddingRight) + gutter;
    const height = rect.height * 1.5 + parseFloat(padding.paddingTop) + parseFloat(padding.paddingBottom);
    host.style.flex = 'none'; host.style.width = `${width}px`; host.style.height = `${height}px`;
    resizable.value = true; await nextTick();
    resizeEvents.length = 0; view.value!.fit();
    return {events: resizeEvents.slice(), screen: {width: rect.width, height: rect.height}, box: {width: host.clientWidth, height: host.clientHeight}};
  },
  unmount() { app.unmount(); },
}});

// Exercise the same image layer with deterministic frame delivery.
import { TerminalImages } from '../src/terminal-images';
const screen = document.createElement('div'); screen.className = 'xterm-screen';
Object.assign(screen.style,{width:'200px',height:'100px'}); const container = document.createElement('div'); container.append(screen); document.body.append(container);
const fake = {element:container,cols:2,rows:1,buffer:{active:{type:'normal',viewportY:0}},getSelectionPosition:()=>undefined} as unknown as Terminal;
let imageCurrent = true; let frameCallback: FrameRequestCallback | undefined;
const images = new TerminalImages(fake, () => imageCurrent);
Object.assign((window as unknown as {fixture:object}).fixture, {
  imageUpdate(id:string) { images.update(snapshot(id)); },
  imageRefresh() {
    window.requestAnimationFrame = callback => { frameCallback = callback; return 42; };
    window.cancelAnimationFrame = () => { frameCallback = undefined; };
    images.refresh();
  },
  imageInvalidate() { imageCurrent = false; },
  imageFire() { const callback = frameCallback; frameCallback = undefined; callback?.(0); },
  imageClear() { images.clear(); },
  imageTiles() { return screen.querySelectorAll('.terminal-image-tile').length; },
  imageRemoveTiles() { screen.querySelector('.terminal-inline-images')?.replaceChildren(); },
});

import { NativeDisplay } from '../src/terminal';
const trimHost=document.createElement('div');document.body.append(trimHost);
const trimTerm=new Terminal({cols:2,rows:2,scrollback:2,allowProposedApi:true});trimTerm.open(trimHost);
const trimDisplay=new NativeDisplay(trimTerm);
function trimSnapshot(keys:string[],history:number):Snapshot {
  const h=header();h.rows=2;h.limits.scrollback=2;h.normal={history,cursor:[0,0],lines:keys};
  h.alternate={history:0,cursor:[0,0],lines:['alt0','alt1']};
  const data=new Map(keys.map(key=>[key,nativeRow(key,key.repeat(2))]));
  data.set('alt0',nativeRow('alt0','  '));data.set('alt1',nativeRow('alt1','  '));
  return {header:h,rows:data,exit:null,error:null,reset:false};
}
Object.assign((window as unknown as {fixture:object}).fixture, {
  async trimStart(){await trimDisplay.apply({...trimSnapshot(['a','b','c','d'],2),reset:true});trimTerm.select(0,1,2);},
  async trimNext(){await trimDisplay.apply(trimSnapshot(['b','c','d','e'],2));},
  trimState(){const b=trimTerm.buffer.normal;return {baseY:b.baseY,selected:trimTerm.getSelection(),rows:Array.from({length:b.length},(_,i)=>b.getLine(i)?.translateToString(true))};},
});
