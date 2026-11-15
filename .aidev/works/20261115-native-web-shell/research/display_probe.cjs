const { Terminal }=require('/workspaces/sodashitsu-main-live-assistant-agents/packages/server/node_modules/@xterm/headless');
const assert=require('node:assert/strict');
const widths=new Map([[0x754c,2],[0x65,1],[0x301,0],[0x1f980,2]]);
const provider={version:'native-display',wcwidth:cp=>widths.get(cp)??1,charProperties(cp,previous){let width=this.wcwidth(cp),join=width===0&&previous!==0;let old=(previous>>1)&3;if(join&&old===0)join=false;else if(join)width=Math.max(width,old);return(width<<1)|(join?1:0);}};
const term=new Terminal({cols:12,rows:3,scrollback:8,allowProposedApi:true});term.unicode.register(provider);term.unicode.activeVersion='native-display';
const write=text=>new Promise(resolve=>term.write(text,resolve));
(async()=>{await write('\x1b[31mA界e\u0301🦀\x1b[0m');let line=term.buffer.active.getLine(0);assert.equal(line.translateToString(true),'A界e\u0301🦀');assert.equal(line.getCell(1).getWidth(),2);assert.equal(line.getCell(2).getWidth(),0);assert.equal(line.getCell(3).getChars(),'e\u0301');assert.equal(line.getCell(4).getWidth(),2);assert.equal(term.buffer.active.cursorX,6);assert(line.getCell(0).isFgPalette());
await write('\r\n\x1b[4:3;58;2;9;8;7munderline');assert(term.buffer.active.getLine(1).getCell(0).isUnderline());
console.log('pinned xterm 6 public Unicode provider + generated display SGR: native column widths/combining/wide/attributes confirmed');term.dispose();})().catch(error=>{console.error(error);process.exitCode=1;});