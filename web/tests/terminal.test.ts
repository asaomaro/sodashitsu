import { Terminal as Headless } from '@xterm/headless';
import type { Terminal } from '@xterm/xterm';
import { afterEach, expect, it, vi } from 'vitest';
import { NativeDisplay, safeLink } from '../src/terminal';
import { readFileSync } from 'node:fs';
import { packetValue, TerminalModel } from '../src/protocol';
import type { Row, Snapshot } from '../src/protocol';
import { header, nativeRow, style } from './fixtures';
const terms:Headless[]=[];
afterEach(()=>{for(const term of terms.splice(0))term.dispose();});
function fixture(){const term=new Headless({cols:2,rows:1,allowProposedApi:true,scrollback:5000});terms.push(term);return {term,display:new NativeDisplay(term as unknown as Terminal)};}
function snapshot(lines:Row[],history=0,cols=2,rows=1):Snapshot {
  const h=header();h.cols=cols;h.rows=rows;h.normal={history,cursor:[0,0],lines:lines.map(r=>r.key)};
  const alt=Array.from({length:rows},(_,i)=>({...nativeRow('alt'+i,' '.repeat(cols)),cells:Array(cols).fill(5)}));h.alternate={history:0,cursor:[0,0],lines:alt.map(r=>r.key)};
  return {header:h,rows:new Map([...lines,...alt].map(r=>[r.key,r])),exit:null,error:null,reset:true};
}
const line=(term:Headless,index:number)=>term.buffer.normal.getLine(index)?.translateToString(false);
it('only applies focus reporting when it changes or the widget is reset',async()=>{
  const {term,display}=fixture(),write=vi.spyOn(term,'write');
  const first=snapshot([nativeRow('one','aa')]);first.header.input.focus_reporting=true;
  await display.apply(first);expect(String(write.mock.lastCall?.[0])).toContain('\x1b[?1004h');
  const same={...first,reset:false};await display.apply(same);expect(String(write.mock.lastCall?.[0])).not.toMatch(/\x1b\[\?1004[hl]/);
  const off={...same,header:{...same.header,input:{...same.header.input,focus_reporting:false}}};
  await display.apply(off);expect(String(write.mock.lastCall?.[0])).toContain('\x1b[?1004l');
  const on={...off,header:{...off.header,input:{...off.header.input,focus_reporting:true}}};
  await display.apply(on);expect(String(write.mock.lastCall?.[0])).toContain('\x1b[?1004h');
  await display.apply({...on,reset:true});expect(String(write.mock.lastCall?.[0])).toContain('\x1b[?1004h');
});
it('paints native wide, combining, colors and current geometry using the public widget',async()=>{
  const {term,display}=fixture();const wide={...nativeRow('one'),text:'A界é🦀',cells:[5,14,0,13,18,0],styles:[{column:0,style:{...style,foreground:{rgb:[1,2,3] as const},underline:'curly' as const},hyperlink:null}]};
  await display.apply(snapshot([wide],0,6));
  expect(line(term,0)).toBe('A界é🦀');expect(term.buffer.normal.getLine(0)!.getCell(1)!.getWidth()).toBe(2);
  expect(term.buffer.normal.getLine(0)!.getCell(3)!.getChars()).toBe('é');
  expect(term.buffer.normal.getLine(0)!.getCell(0)!.getFgColor()).toBe(0x010203);
});
it('maintains native scrollback and soft versus hard row boundaries',async()=>{
  const {term,display}=fixture();const a={...nativeRow('a','aa'),wrapped:true},b=nativeRow('b','bb'),c=nativeRow('c','cc');
  await display.apply(snapshot([a,b,c],2));
  expect(term.buffer.normal.baseY).toBe(2);expect([0,1,2].map(i=>line(term,i))).toEqual(['aa','bb','cc']);
  expect(term.buffer.normal.getLine(1)!.isWrapped).toBe(true);expect(term.buffer.normal.getLine(2)!.isWrapped).toBe(false);
});
it('limits local history without changing native frames and keeps later rows aligned',async()=>{
  const term=new Headless({cols:2,rows:1,allowProposedApi:true,scrollback:5000});terms.push(term);
  const display=new NativeDisplay(term as unknown as Terminal,2);
  const rows=['aa','bb','cc','dd'].map((text,i)=>nativeRow(String(i),text));
  const first=snapshot(rows,3);await display.apply(first);
  expect(first.header.normal.history).toBe(3);
  expect(term.options.scrollback).toBe(2);
  expect(term.buffer.normal.baseY).toBe(2);
  expect([0,1,2].map(i=>line(term,i))).toEqual(['bb','cc','dd']);
  const next=snapshot([...rows,nativeRow('4','ee')],4);(next as {reset:boolean}).reset=false;
  await display.apply(next);
  expect(term.buffer.normal.baseY).toBe(2);
  expect([0,1,2].map(i=>line(term,i))).toEqual(['cc','dd','ee']);
});
it('supports a local history limit of zero',async()=>{
  const term=new Headless({cols:2,rows:1,allowProposedApi:true,scrollback:5000});terms.push(term);
  const display=new NativeDisplay(term as unknown as Terminal,0);
  await display.apply(snapshot([nativeRow('a','aa'),nativeRow('b','bb')],1));
  expect(term.buffer.normal.baseY).toBe(0);expect(line(term,0)).toBe('bb');
});
it('appends changed old visible rows before they become history and trims by current row keys',async()=>{
  const {term,display}=fixture();const first=snapshot([nativeRow('a','aa'),nativeRow('b','bb'),nativeRow('c','cc')],1,2,2);
  await display.apply(first);
  const second=snapshot([first.rows.get('a')!,first.rows.get('b')!,nativeRow('c2','c!'),nativeRow('d','dd')],2,2,2);(second as {reset:boolean}).reset=false;
  await display.apply(second);expect([0,1,2,3].map(i=>line(term,i))).toEqual(['aa','bb','c!','dd']);
  expect(term.buffer.normal.baseY).toBe(2);
});
it('reconstructs changed historical rows and switches alternate buffers without losing native normal state',async()=>{
  const {term,display}=fixture();const first=snapshot([nativeRow('a','aa'),nativeRow('b','bb')],1);await display.apply(first);
  const second=snapshot([nativeRow('a2','a!'),first.rows.get('b')!],1);(second as {reset:boolean}).reset=false;
  second.header.alternate_active=true;const alt=nativeRow('alternate','ZZ');second.header.alternate.lines=['alternate'];(second.rows as Map<string,Row>).set('alternate',alt);
  await display.apply(second);expect(term.buffer.active.type).toBe('alternate');expect(term.buffer.active.getLine(0)!.translateToString()).toBe('ZZ');
  const third={...second,header:{...second.header,alternate_active:false},reset:false};await display.apply(third);
  expect(term.buffer.active.type).toBe('normal');expect([0,1].map(i=>line(term,i))).toEqual(['a!','bb']);
});
it('never interprets a native tab or unsafe hyperlink as output commands',async()=>{
  const {term,display}=fixture();const row={...nativeRow('tab','\tX'),styles:[{column:0,style,hyperlink:'https://example.test/\x1b[2J'}]};
  await display.apply(snapshot([row]));expect(line(term,0)).toBe(' X');
  expect(safeLink('javascript:alert(1)')).toBeNull();expect(safeLink('https://example.test/\x1b')).toBeNull();expect(safeLink('https://example.test/a')).toBe('https://example.test/a');
});
it('keeps newly wrapped visible rows joined when a later frame moves them into history',async()=>{
  const {term,display}=fixture();const first=snapshot([nativeRow('a','aa'),nativeRow('b','bb'),nativeRow('c','cc')],1,2,2);await display.apply(first);
  const next=snapshot([first.rows.get('a')!,{...nativeRow('b2','b!'),wrapped:true},nativeRow('c2','c!'),nativeRow('d','dd'),nativeRow('e','ee')],3,2,2);(next as {reset:boolean}).reset=false;
  await display.apply(next);expect([0,1,2,3,4].map(i=>line(term,i))).toEqual(['aa','b!','c!','dd','ee']);
  expect(term.buffer.normal.getLine(2)!.isWrapped).toBe(true);
});

it('discards widget scrollback when the native history shrinks to zero',async()=>{
  const {term,display}=fixture(),kept=nativeRow('kept','bb');
  await display.apply(snapshot([nativeRow('removed','aa'),kept],1));
  const next=snapshot([kept]);(next as {reset:boolean}).reset=false;
  await display.apply(next);expect(term.buffer.normal.baseY).toBe(0);expect(term.buffer.normal.length).toBe(1);expect(line(term,0)).toBe('bb');
});
it('exposes only snapshots whose paint has completed',async()=>{
  const {display}=fixture();const first=snapshot([nativeRow('a','aa')]);
  expect(display.paintedSnapshot()).toBeNull();
  const work=display.apply(first);expect(display.paintedSnapshot()).toBeNull();
  await work;expect(display.paintedSnapshot()).toBe(first);
  const second=snapshot([nativeRow('b','bb')]);const next=display.apply(second);
  expect(display.paintedSnapshot()).toBeNull();await next;expect(display.paintedSnapshot()).toBe(second);
  display.dispose();expect(display.paintedSnapshot()).toBeNull();
});

it('keeps native row positions after history is removed before the widget reaches its limit',async()=>{
  const {term,display}=fixture();
  const a=nativeRow('a','aa'),b=nativeRow('b','bb'),c=nativeRow('c','cc');
  const first=snapshot([a,b,c],1,2,2);await display.apply(first);
  // Same transition as captured seq4→5: one old key removed, three rows added.
  const next=snapshot([b,c,nativeRow('d','dd'),nativeRow('e','ee'),nativeRow('f','ff')],3,2,2);
  (next as {reset:boolean}).reset=false;
  await display.apply(next);
  expect(term.buffer.normal.baseY).toBe(next.header.normal.history);
  expect([0,1,2,3,4].map(i=>line(term,i))).toEqual(['bb','cc','dd','ee','ff']);
  expect(line(term,term.buffer.normal.baseY)).toBe('ee');
});

it('keeps incremental painting when xterm naturally trims at its scrollback limit',async()=>{
  const {term,display}=fixture();
  const a=nativeRow('a','aa'),b=nativeRow('b','bb'),c=nativeRow('c','cc'),d=nativeRow('d','dd');
  const first=snapshot([a,b,c,d],2,2,2);first.header.limits.scrollback=2;await display.apply(first);
  const reset=vi.spyOn(term,'reset');
  const next=snapshot([b,c,d,nativeRow('e','ee')],2,2,2);next.header.limits.scrollback=2;(next as {reset:boolean}).reset=false;
  await display.apply(next);
  expect(reset).not.toHaveBeenCalled();
  expect(term.buffer.normal.baseY).toBe(2);
  expect([0,1,2,3].map(i=>line(term,i))).toEqual(['bb','cc','dd','ee']);
});

it('replays the captured same-run image history trim with aligned widget rows',async()=>{
  const packets:unknown[]=JSON.parse(readFileSync(new URL('./terminal-history-trim-fixture.json',import.meta.url),'utf8'));
  const first=packets[0] as {pane_id:string;run_id:string};
  const model=new TerminalModel();model.expect(first.pane_id,first.run_id);
  const {term,display}=fixture();let count=0;
  for(const raw of packets){
    const bytes=JSON.stringify(raw).length,event=packetValue(raw,bytes);
    if(!('event' in event)||event.event!=='terminal_begin'&&event.event!=='terminal_rows'&&event.event!=='terminal_commit')throw Error('unexpected packet');
    const value=model.apply(event,bytes);if(!value)continue;
    await display.apply(value);count++;
    expect(term.buffer.normal.baseY).toBe(value.header.normal.history);
    if(value.header.sequence==='5'){
      const marker=value.header.normal.lines.findIndex(key=>value.rows.get(key)?.text.includes('IMAGE_A_2'));
      const image=[...value.graphics!.rows].find(([,spans])=>spans.some(span=>span.image==='2'))![0];
      expect(value.header.normal.lines.indexOf(image)).toBe(marker+1);
      expect(line(term,marker)).toContain('IMAGE_A_2');
      expect(marker-term.buffer.normal.viewportY).toBe(0);
    }
  }
  expect(count).toBe(2);
});

it('skips redundant term.options.theme writes on unchanged frames while respecting external theme overwrites',async()=>{
  const {term,display}=fixture();
  let themeWrites=0;
  let storedTheme=term.options.theme;
  Object.defineProperty(term.options,'theme',{
    configurable:true,
    get:()=>storedTheme,
    set:(value)=>{themeWrites++;storedTheme=value;},
  });
  const first=snapshot([nativeRow('a','aa')]);
  await display.apply(first);
  expect(themeWrites).toBe(1);
  // Same theme/palette on subsequent frames must not trigger redundant xterm theme writes.
  const second=snapshot([nativeRow('b','bb')]);(second as {reset:boolean}).reset=false;
  await display.apply(second);
  expect(themeWrites).toBe(1);
  // External overwrite (e.g., TerminalRegistry.setTheme) must be detected and re-synced on next apply.
  storedTheme={...storedTheme,background:'#112233'};
  const third=snapshot([nativeRow('c','cc')]);(third as {reset:boolean}).reset=false;
  await display.apply(third);
  expect(themeWrites).toBe(2);
  // Explicit palette change must also write the updated theme.
  const fourth=snapshot([nativeRow('d','dd')]);(fourth as {reset:boolean}).reset=false;
  fourth.header.palette=[['background',[1,2,3]]];
  await display.apply(fourth);
  expect(themeWrites).toBe(3);
  expect(storedTheme?.background).toBe('#010203');
});
