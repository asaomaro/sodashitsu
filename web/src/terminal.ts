import type { Terminal, IUnicodeVersionProvider, ITheme } from '@xterm/xterm';
import { cells, type Snapshot, type Row, type Color, type RGB, type Style, type BufferOrder, type HostPalette } from './protocol';
const ESC='\x1b', CSI=ESC+'[';
const position=(x:number,y:number)=>`${CSI}${y+1};${x+1}H`;
const colorKey=(color:Color)=>JSON.stringify(color);
const dim=(rgb:RGB):RGB=>rgb.map(c=>Math.floor(c*0.66)) as unknown as RGB;
export function resolveColor(color:Color,snapshot:Snapshot):RGB {
  const h=snapshot.header,override=h.palette.find(([key])=>colorKey(key)===colorKey(color));
  if(override)return override[1];
  if(typeof color==='string') {
    if(color==='bright_foreground')return h.host_palette.foreground;
    if(color==='dim_foreground')return dim(h.host_palette.foreground);
    return h.host_palette[color];
  }
  if('rgb' in color)return color.rgb;
  if('dim' in color)return dim(h.host_palette.ansi[color.dim]!);
  return h.host_palette.ansi[color.indexed]!;
}
const hex=(rgb:RGB)=>'#'+rgb.map(n=>n.toString(16).padStart(2,'0')).join('');
export function theme(snapshot:Snapshot, current:ITheme = {}):ITheme {
  return {...current,foreground:hex(resolveColor('foreground',snapshot)),background:hex(resolveColor('background',snapshot)),cursor:hex(resolveColor('cursor',snapshot))};
}
function sgr(style:Style,snapshot:Snapshot):string {
  const codes:string[]=['0'];
  const flags:[keyof Style,string][]=[['bold','1'],['dim','2'],['italic','3'],['blink','5'],['inverse','7'],['hidden','8'],['strikethrough','9'],['overline','53']];
  for(const [name,code] of flags)if(style[name])codes.push(code);
  const under={none:0,single:1,double:2,curly:3,dotted:4,dashed:5}[style.underline];if(under)codes.push(`4:${under}`);
  codes.push(`38;2;${resolveColor(style.foreground,snapshot).join(';')}`,`48;2;${resolveColor(style.background,snapshot).join(';')}`);
  if(style.underline_color)codes.push(`58;2;${resolveColor(style.underline_color,snapshot).join(';')}`);
  return CSI+codes.join(';')+'m';
}
export function safeLink(uri:string|null):string|null {
  if(!uri||/[\x00-\x20\x7f-\x9f]/u.test(uri))return null;
  try {const url=new URL(uri);return ['http:','https:'].includes(url.protocol)?url.href:null;}catch{return null;}
}
/** Widget widths come from the current native cells, never from a server profile negotiation. */
export class NativeWidths implements IUnicodeVersionProvider {
  readonly version='native-cells';private widths=new Map<number,0|1|2>();
  private counts=new Map<number,number>();private rows=new Map<string,Map<number,0|1|2>>();
  update(snapshot:Snapshot):void {
    // The dictionary retains only current rows; unchanged history does not rescan every cell.
    for(const [key,characters] of this.rows)if(!snapshot.rows.has(key)) {
      for(const cp of characters.keys()) {const count=this.counts.get(cp)!-1;if(count===0){this.counts.delete(cp);this.widths.delete(cp);}else this.counts.set(cp,count);}
      this.rows.delete(key);
    }
    for(const [key,row] of snapshot.rows)if(!this.rows.has(key)) {
      const characters=new Map<number,0|1|2>();
      for(const cell of cells(row)) {let first=true;for(const c of cell.text){characters.set(c.codePointAt(0)!,first?cell.width as 0|1|2:0);first=false;}}
      this.rows.set(key,characters);
      for(const [cp,width] of characters){this.widths.set(cp,width);this.counts.set(cp,(this.counts.get(cp)??0)+1);}
    }
  }
  wcwidth(cp:number):0|1|2{return this.widths.get(cp)??1;}
  charProperties(cp:number,previous:number):number {
    let width:number=this.wcwidth(cp),join=width===0&&((previous>>1)&3)!==0;
    if(join)width=(previous>>1)&3;
    return (width<<1)|(join?1:0);
  }
}
function paintRow(row:Row,snapshot:Snapshot):string {
  let output='',span=0;
  for(const cell of cells(row)) {
    const next=row.styles[span];
    if(next?.column===cell.column) {
      const uri=safeLink(next.hyperlink);output+=`${ESC}]8;;${uri??''}${ESC}\\`+sgr(next.style,snapshot);span++;
    }
    // A native tab occupies a column plus existing blanks. Never interpret it as a paint command.
    if(cell.width)output+=cell.text==='\t'?' ':cell.text;
  }
  return output+`${ESC}]8;;${ESC}\\`;
}
function rowAt(snapshot:Snapshot,order:BufferOrder,index:number):Row{return snapshot.rows.get(order.lines[index]!)!;}
function paintLines(snapshot:Snapshot,order:BufferOrder,start:number,end:number):string {
  let output='';
  for(let i=start;i<end;i++) {
    if(i>start)output+=rowAt(snapshot,order,i-1).wrapped?'':'\r\n';
    // EL resets stale wrapped-from-previous state only on a hard newline.
    if(i===0||!rowAt(snapshot,order,i-1).wrapped)output+=CSI+'2K';
    output+=paintRow(rowAt(snapshot,order,i),snapshot);
  }
  return output;
}
function modes(snapshot:Snapshot, focusChanged:boolean):string {
  const input=snapshot.header.input;
  const settings:[number,boolean][]=[[1,input.application_cursor],[2004,input.bracketed_paste],...(focusChanged?[[1004,input.focus_reporting] as [number,boolean]]:[]),[1000,input.mouse_click],[1002,input.mouse_drag],[1003,input.mouse_motion],[1006,input.mouse_sgr],[1007,input.alternate_scroll],[25,snapshot.header.cursor.visible]];
  // All mouse protocols are reset before enabling the current one; they are mutually exclusive in the widget.
  let result=CSI+'?1000l'+CSI+'?1002l'+CSI+'?1003l'+CSI+'?1006l';
  for(const [code,enabled] of settings)if(enabled||![1000,1002,1003,1006].includes(code))result+=`${CSI}?${code}${enabled?'h':'l'}`;
  return result+ESC+(input.application_keypad?'=':'>')+CSI+'20'+(input.line_feed_new_line?'h':'l');
}
function captureSnapshotOverlay(term:Terminal, snapshot:Snapshot):HTMLElement|null {
  const host=term.element?.querySelector('.xterm-screen') as HTMLElement|null;
  if(!host||typeof document==='undefined')return null;
  const w=host.clientWidth,h=host.clientHeight;
  if(w<=0||h<=0)return null;
  const dpr=typeof window!=='undefined'&&window.devicePixelRatio?Math.min(window.devicePixelRatio,2):1;
  const canvas=document.createElement('canvas');
  canvas.width=Math.max(1,Math.round(w*dpr));
  canvas.height=Math.max(1,Math.round(h*dpr));
  canvas.style.cssText=`position:absolute;left:0;top:0;width:${w}px;height:${h}px;pointer-events:none;z-index:20;`;
  const ctx=canvas.getContext('2d');
  if(!ctx)return null;
  ctx.scale(dpr,dpr);
  const bg=hex(resolveColor('background',snapshot));
  ctx.fillStyle=bg;
  ctx.fillRect(0,0,w,h);
  const hdr=snapshot.header;
  const cols=Math.max(1,hdr.cols),rows=Math.max(1,hdr.rows);
  const cellW=w/cols,cellH=h/rows;
  const fontSize=term.options.fontSize??14;
  const fontFamily=term.options.fontFamily??'monospace';
  ctx.textBaseline='top';
  const order=hdr.alternate_active?hdr.alternate:hdr.normal;
  const start=hdr.alternate_active?0:order.history;
  const padY=Math.max(0,(cellH-fontSize)*0.5);
  for(let y=0;y<rows&&start+y<order.lines.length;y++) {
    const row=snapshot.rows.get(order.lines[start+y]!);
    if(!row)continue;
    let spanIdx=0;
    let curFg=hex(resolveColor('foreground',snapshot));
    let curBg=bg;
    let curBold=false;
    for(const cell of cells(row)) {
      const next=row.styles[spanIdx];
      if(next?.column===cell.column) {
        curFg=hex(resolveColor(next.style.foreground,snapshot));
        curBg=hex(resolveColor(next.style.background,snapshot));
        curBold=next.style.bold;
        spanIdx++;
      }
      if(!cell.width)continue;
      const x=cell.column*cellW;
      const py=y*cellH;
      if(curBg!==bg) {
        ctx.fillStyle=curBg;
        ctx.fillRect(x,py,cell.width*cellW+0.5,cellH+0.5);
      }
      if(cell.text&&cell.text!==' '&&cell.text!=='\t') {
        ctx.font=`${curBold?'bold ':''}${fontSize}px ${fontFamily}`;
        ctx.fillStyle=curFg;
        ctx.fillText(cell.text,x,py+padY);
      }
    }
  }
  host.appendChild(canvas);
  return canvas;
}

/** Public widget API only. The application VT stream is never fed to this renderer. */
export class NativeDisplay {
  private previous:Snapshot|null=null;private disposed=false;private painting=0;
  private normalDirty=false;
  private hostPalette:HostPalette|null=null;
  private widths=new NativeWidths();
  constructor(readonly term:Terminal, private readonly scrollbackLimit?:number) {term.unicode.register(this.widths);term.unicode.activeVersion=this.widths.version;}
  dispose():void {this.disposed=true;this.previous=null;this.normalDirty=false;}
  paintedSnapshot():Snapshot|null {return this.painting?null:this.previous;}
  async apply(snapshot:Snapshot, paletteOnly=false):Promise<void> {
    if(this.disposed)return;
    if(this.scrollbackLimit !== undefined) {
      const normal=snapshot.header.normal, history=Math.min(normal.history,this.scrollbackLimit);
      if(history!==normal.history) snapshot={...snapshot,header:{...snapshot.header,normal:{...normal,history,lines:normal.lines.slice(normal.history-history)}}};
    }
    if(this.hostPalette) {
      const palette=this.hostPalette, original=snapshot.header.host_palette;
      snapshot={...snapshot,header:{...snapshot.header,host_palette:{...palette,
        ansi:original.ansi.map((color,index)=>index<16?palette.ansi[index]??color:color)}}};
    }
    this.painting++;
    try { await this.paint(snapshot,paletteOnly); } finally { this.painting--; }
  }
  async setPalette(palette:HostPalette, snapshot:Snapshot):Promise<void> {
    this.hostPalette=palette;
    await this.apply(snapshot,true);
  }
  configurePalette(palette:HostPalette):void { this.hostPalette=palette; }
  private async paint(snapshot:Snapshot,paletteOnly=false):Promise<void> {
    const h=snapshot.header,old=this.previous;
    const viewport=this.term.buffer.active.viewportY,atBottom=viewport===this.term.buffer.active.baseY;
    this.widths.update(snapshot);
    const nextTheme=theme(snapshot,this.term.options.theme),curTheme=this.term.options.theme;
    if(!curTheme||curTheme.foreground!==nextTheme.foreground||curTheme.background!==nextTheme.background||curTheme.cursor!==nextTheme.cursor)this.term.options.theme=nextTheme;
    const nextCursorStyle=h.cursor.shape==='beam'?'bar':h.cursor.shape==='underline'?'underline':'block';
    if(this.term.options.cursorStyle!==nextCursorStyle)this.term.options.cursorStyle=nextCursorStyle;
    if(this.term.options.cursorBlink!==h.cursor.blinking)this.term.options.cursorBlink=h.cursor.blinking;
    let full=paletteOnly||!old||snapshot.reset||(this.normalDirty&&!h.alternate_active)||old.header.normal.history>h.normal.history||old.header.cols!==h.cols||old.header.rows!==h.rows||JSON.stringify(old.header.palette)!==JSON.stringify(h.palette)||JSON.stringify(old.header.host_palette)!==JSON.stringify(h.host_palette);
    const inPlaceAltFull=full&&!!old&&!snapshot.reset&&old.header.alternate_active&&h.alternate_active;
    let dropped=0,added=0;
    if(!full&&old) {
      const oldOrder=old.header.normal,order=h.normal;
      const indices=new Map(oldOrder.lines.map((key,i)=>[key,i]));
      const anchor=order.lines.findIndex(key=>indices.has(key));
      if(anchor<0)full=true;
      else {
        dropped=indices.get(order.lines[anchor]!)!-anchor;
        added=order.lines.length-oldOrder.lines.length+dropped;
        if(dropped<0||added<0||dropped>oldOrder.lines.length)full=true;
        // xterm can discard leading history only by its own scrollback limit.
        // If the native trim differs, reconstruct before mapping its rows to the viewport.
        if(!full&&Math.min(this.term.buffer.normal.baseY+added,this.term.options.scrollback??0)!==order.history)full=true;
        // Changes to already historical cells need a reconstruction: public VT cannot address scrollback.
        for(let i=0;!full&&i<Math.min(order.history,oldOrder.history-dropped);i++)if(order.lines[i]!==oldOrder.lines[i+dropped])full=true;
      }
    }
    let output=CSI+'?2026h'+CSI+'?25l';
    let freezeOverlay:HTMLElement|null=null;
    const sizeChanged=!!old&&(old.header.cols!==h.cols||old.header.rows!==h.rows);
    if(full&&old&&(!paletteOnly||sizeChanged)) {
      // Paint previous Snapshot onto an independent 2D canvas overlay before `term.resize`
      // (which clears WebGL canvases immediately) or `CSI 2J + CSI 3J` full rebuild.
      freezeOverlay=captureSnapshotOverlay(this.term,old);
    }
    try {
    if(inPlaceAltFull) {
      // Smooth in-place repaint for alternate-screen TUI apps (e.g. Claude/Codex/Agy/vim)
      // on resize or split: stay on the alternate buffer, avoid CSI 2J / normal-buffer
      // 1000-line rebuild, and overwrite each row directly so existing panes never flash blank.
      this.normalDirty=true;
      if(this.term.cols!==h.cols||this.term.rows!==h.rows) this.term.resize(h.cols,h.rows);
      for(let y=0;y<h.rows;y++) {
        output+=position(0,y)+paintRow(rowAt(snapshot,h.alternate,y),snapshot)+CSI+'K';
      }
    } else if(full) {
      this.normalDirty=false;
      if(this.term.cols!==h.cols||this.term.rows!==h.rows) this.term.resize(h.cols,h.rows);
      const nextScrollback=Math.min(h.limits.scrollback,this.scrollbackLimit??h.limits.scrollback);
      if(this.term.options.scrollback!==nextScrollback) this.term.options.scrollback=nextScrollback;
      if(!h.alternate_active&&h.normal.history===0&&!old?.header.alternate_active) {
        // No scrollback to rebuild: overwrite visible rows in place without CSI 2J blank flash.
        output+=CSI+'0m'+position(0,0);
        for(let y=0;y<h.normal.lines.length;y++) {
          output+=position(0,y)+paintRow(rowAt(snapshot,h.normal,y),snapshot)+CSI+'K';
        }
        output+=CSI+'J';
      } else {
        // Atomic clear + repaint inside Synchronized Output (DEC 2026) instead of synchronous
        // `this.term.reset()`, eliminating the blank-black flash on resize / tab switch / full repaint.
        output+=CSI+'?47l'+CSI+'0m'+CSI+'2J'+CSI+'3J'+CSI+'H';
        output+=paintLines(snapshot,h.normal,0,h.normal.lines.length);
      }
    } else if(old) {
      const oldNormal=old.header.normal,order=h.normal;
      const normalChanged=added!==0||order.lines.some((key,i)=>key!==oldNormal.lines[i]);
      if(old.header.alternate_active&&(!h.alternate_active||normalChanged))output+=CSI+'?47l';
      if(normalChanged) {
        if(added) {
          // Update the old visible rows before they become history, then append actual rows.
          const startVisible=Math.max(0,oldNormal.history-dropped),oldY=Math.max(0,dropped-oldNormal.history);
          const start=order.lines.length-added;
          output+=position(0,oldY)+paintLines(snapshot,order,startVisible,start);
          for(let i=start;i<order.lines.length;i++)output+=(i>0&&rowAt(snapshot,order,i-1).wrapped?'':'\r\n')+paintRow(rowAt(snapshot,order,i),snapshot);
          // Repaint the finite visible grid, keeping the existing scrollback/selection intact.
          output+=position(0,0)+paintLines(snapshot,order,order.history,order.lines.length);
        } else {
          // Only repaint visible rows whose content key actually changed.
          for(let y=0;y<h.rows;y++) {
            const idx=order.history+y,oldIdx=oldNormal.history+y;
            if(idx<order.lines.length&&order.lines[idx]!==oldNormal.lines[oldIdx]) {
              output+=position(0,y)+paintRow(rowAt(snapshot,order,idx),snapshot)+CSI+'K';
            }
          }
        }
      }
      if(h.alternate_active) {
        const switched=!old.header.alternate_active||normalChanged;
        if(switched) {
          output+=CSI+'?47h'+position(0,0)+paintLines(snapshot,h.alternate,0,h.rows);
        } else {
          for(let y=0;y<h.rows;y++) {
            if(h.alternate.lines[y]!==old.header.alternate.lines[y]) {
              output+=position(0,y)+paintRow(rowAt(snapshot,h.alternate,y),snapshot)+CSI+'K';
            }
          }
        }
      }
    }
    if(full&&!inPlaceAltFull&&h.alternate_active)output+=CSI+'?47h'+paintLines(snapshot,h.alternate,0,h.rows);
    const active=h.alternate_active?h.alternate:h.normal;
    // Re-enabling 1004 on every repaint makes xterm report focus on every frame.
    output+=CSI+'0m'+position(Math.min(active.cursor[0],h.cols-1),active.cursor[1])+modes(snapshot,!paletteOnly&&(full||old?.header.input.focus_reporting!==h.input.focus_reporting))+CSI+'?2026l';
    await new Promise<void>(resolve=>this.term.write(output,resolve));
    if(this.disposed)return;this.previous=snapshot;
    if(!h.alternate_active){
      const nextLine=atBottom?this.term.buffer.active.baseY:Math.max(0,viewport-dropped);
      if(this.term.buffer.active.viewportY!==nextLine) {
        if(atBottom)this.term.scrollToBottom();else this.term.scrollToLine(nextLine);
      }
    }
    } finally {
      if(freezeOverlay) {
        const el=freezeOverlay;
        if(typeof requestAnimationFrame==='function')requestAnimationFrame(()=>requestAnimationFrame(()=>el.remove()));
        else el.remove();
      }
    }
  }
  selectionText():string {
    const snapshot=this.previous,selection=this.term.getSelectionPosition();
    if(!snapshot||!selection)return '';
    const order=snapshot.header.alternate_active?snapshot.header.alternate:snapshot.header.normal;
    let result='';
    for(let y=selection.start.y;y<=selection.end.y&&y<order.lines.length;y++) {
      const row=rowAt(snapshot,order,y),start=y===selection.start.y?selection.start.x:0,end=y===selection.end.y?selection.end.x:snapshot.header.cols;
      let line='';for(const cell of cells(row))if(cell.column>=start&&cell.column<end)line+=cell.text;
      if(y<selection.end.y&&!row.wrapped)line=line.replace(/ +$/u,'');
      result+=line;if(y<selection.end.y&&!row.wrapped)result+='\n';
    }
    return result;
  }
}
