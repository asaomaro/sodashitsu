import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { join, resolve, win32 } from 'node:path';
import assert from 'node:assert/strict';
import { checkOutputBoundary } from '../../../tools/compat/output.mjs';
const [reference, destination] = process.argv.slice(2);
assert(reference && destination);
const ref = resolve(reference), out = resolve(destination);
await checkOutputBoundary(ref, out);
const git = (...args) => execFileSync('git', ['-C', ref, ...args], { encoding: 'utf8' }).trim();
assert.equal(git('rev-parse', 'HEAD'), '176b20258b2082fa92b70abebc07e08e3023caef');
assert.equal(git('status', '--porcelain', '--untracked-files=no'), '');
const require = createRequire(join(ref, 'packages/server/package.json'));
const rootRequire = createRequire(join(ref, 'package.json'));
const ts = rootRequire('typescript');
const paths = ['packages/server/src/terminal/Mirror.ts', 'packages/server/src/terminal/cellPixels.ts', 'packages/protocol/src/theme.ts', 'packages/tui/src/term/PaneTerminal.ts'];
const texts = await Promise.all(paths.map(p => readFile(join(ref, p), 'utf8')));
const trees = texts.map((s, i) => ts.createSourceFile(paths[i], s, ts.ScriptTarget.Latest, true));
const declarations = [];
const helpers = new Set(['appearanceReport', 'hexToXtermRgb', 'parseOsc7', 'parseOsc9Cwd', 'sanitizeOsc']);
for (const n of trees[0].statements) if ((ts.isClassDeclaration(n) && n.name?.text === 'XtermMirror') || (ts.isFunctionDeclaration(n) && helpers.has(n.name?.text))) declarations.push(n.getText(trees[0]));
assert.equal(declarations.length, 6);
for (const n of trees[0].statements) if (ts.isVariableStatement(n) && n.declarationList.declarations.some(d => d.name.getText(trees[0]) === 'DRAIN_LOW_WATERMARK')) declarations.push(n.getText(trees[0]));
for (const n of trees[1].statements) if ((ts.isFunctionDeclaration(n) && n.name?.text === 'windowPixels') || (ts.isVariableStatement(n) && n.declarationList.declarations.some(d => d.name.getText(trees[1]) === 'CELL_PIXELS'))) declarations.push(n.getText(trees[1]));
for (const n of trees[2].statements) if (ts.isVariableStatement(n) && n.declarationList.declarations.some(d => ['DEFAULT_THEME', 'DEFAULT_THEME_NAME', 'THEME_APPEARANCE'].includes(d.name.getText(trees[2])))) declarations.push(n.getText(trees[2]));
const paneClass=trees[3].statements.find(n=>ts.isClassDeclaration(n)&&n.name?.text==='PaneTerminal');
const hyperlink=paneClass.members.find(n=>n.name?.getText(trees[3])==='hyperlinkAt').getText(trees[3]);
const unicodeStatements=paneClass.members.find(ts.isConstructorDeclaration).body.statements.map(n=>n.getText(trees[3])).filter(s=>s.includes('new Unicode11Addon')||s.includes('unicode.activeVersion'));
assert.equal(unicodeStatements.length,2);
const observerCode='class LinkObserver { constructor(term:any){this.term=term;} '+hyperlink+' } function applyUnicode(this:any){'+unicodeStatements.join('\n')+'}';
const code = 'const {Terminal} = xtermHeadless; const {SerializeAddon} = xtermAddonSerialize;\n' + declarations.map(s => s.replace(/^export\s+/, '')).join('\n')+'\n'+observerCode;
const erased = ts.transpileModule(code, { compilerOptions: { target: ts.ScriptTarget.ES2024, module: ts.ModuleKind.ESNext } }).outputText;
const { XtermMirror, DEFAULT_THEME, LinkObserver, applyUnicode, parseOsc7, parseOsc9Cwd } = new Function('xtermHeadless', 'xtermAddonSerialize', 'win32', 'Unicode11Addon', erased + '\nreturn {XtermMirror, DEFAULT_THEME, LinkObserver, applyUnicode, parseOsc7, parseOsc9Cwd};')(require('@xterm/headless'), require('@xterm/addon-serialize'), win32, createRequire(join(ref,'packages/tui/package.json'))('@xterm/addon-unicode11').Unicode11Addon);
const cases = [];
function add(name, text, cols = 12, rows = 4, extra = []) { cases.push({ name, cols, rows, scrollback: 8, ops: [{ write: text }, ...extra] }); }
add('empty', ''); add('plain', 'hello\r\nworld'); add('wrap', '0123456789abcdefghijklm\r\nlast');
add('history', Array.from({length: 14}, (_, i) => `line${i}\r\n`).join(''));
add('tabs-cr-bs', 'a\tb\rZ\bY'); add('erase', '0123456789\r\x1b[3C\x1b[Kx\x1b[2Jnew');
add('cursor-save', 'abc\x1b7\x1b[3;4Hq\x1b8Z'); add('scroll-region', 'a\r\nb\r\nc\r\nd\x1b[2;3r\x1b[3;1HX\r\nY');
add('attributes', '\x1b[1;2;3;4;5;7;8;9mX\x1b[0mY\x1b[38;2;12;34;56;48;5;200mZ');
add('underline', '\x1b[4:3mwave\x1b[24m'); add('alt', 'normal\x1b[?1049hother'); add('alt-roundtrip', 'normal\x1b[?1049halt\x1b[?1049lback');
add('modes', '\x1b[?1;2004;25l\x1b[?1000;1006h\x1b[4hA'); add('origin', '\x1b[2;4r\x1b[?6h\x1b[1;1HA');
add('title-progress-cwd', '\x1b]2;title\x07\x1b]9;4;1;42\x07\x1b]7;file://host/tmp/a%20b\x07');
add('osc9-cwd', '\x1b]9;9;"/tmp/a #b"\x1b\\'); add('osc8-link', '\x1b]8;;https://example.test\x1b\\link\x1b]8;;\x1b\\');
add('queries', '\x1b[c\x1b[>c\x1b[6n\x1b[?25$p\x1bP$qm\x1b\\');
add('unanswered', '\x1b[>q\x1b[18t\x1b[?u'); add('pixel-queries', '\x1b[14t\x1b[16t');
add('color-queries', '\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07\x1b]4;1;?;15;?\x07');
add('appearance-grouped', '\x1b[?2031;1049h\x1b[?996n', 12, 4, [{appearance:'light'}, {appearance:'light'}, {write:'\x1b[?2031;1049l'}]);
add('ris', 'old\x1b[?1;2004h\x1bcnew'); add('decstr', '\x1b[?25l\x1b[3 q\x1b[!pnew');
for (const [name, text] of [['cjk','あいうえお漢字'], ['emoji','A😀🙂🫠B'], ['combining','e\u0301o\u0308'], ['zwj','👩‍💻🏳️‍🌈'], ['regional','🇯🇵🇺🇸'], ['variation','©️☀️1️⃣']]) add(name, text, 8, 4);
add('resize-reflow', '0123456789abcdefghijklmnopqrstuvwxyz', 12, 4, [{resize:[8,4]}, {write:'END'}, {resize:[16,6]}]);
add('resize-alt', 'normal\x1b[?1049halt', 12, 4, [{resize:[8,3]}, {write:'\x1b[?1049l'}]);
add('insert-write', 'abcdef\r\x1b[3C\x1b[4hX');
add('wrap-disabled', '\x1b[?7l0123456789abcdef', 8, 3);
add('reverse-wrap', '0123456789\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('focus', '\x1b[?1004h');
add('erase-attributes', '\x1b[31;44;1mABCD\r\x1b[2C\x1b[K');
add('wide-border', 'abcdefg漢Z', 8, 4);
add('metadata-reset', '\x1b]2;before\x07\x1b]9;4;1;42\x07\x1b]7;file:///tmp/before\x07\x1bcafter');
add('width-growth', '0123456789abcdefghijkl', 8, 4, [{resize:[12,4]}]);
add('grow-pending-wrap', '12345678', 8, 3, [{resize:[12,3]},{write:'X'}]);
add('rows-grow-pending-wrap', '12345678', 8, 3, [{resize:[8,4]},{write:'X'}]);
add('rows-shrink', 'a\r\nb\r\nc\r\nd\r\ne', 8, 4, [{resize:[8,2]}]);
add('overline', '\x1b[53mover\x1b[55moff');
add('indexed-low', '\x1b[38;5;1mindex\x1b[31mstandard');
add('one-column-wide', '漢A', 1, 4);
add('split-controls', '', 12, 4, [...'A\x1b[31m紅\x1b[0m\x1b]2;split\x1b\\'].map(write => ({write})));

// Attribute/mode contract expansion; original class/method bodies above remain unchanged.
add('blink-set-clear', '\x1b[5mA\x1b[25mB');
add('blink-fast-ignored', '\x1b[6mA\x1b[5mB\x1b[6mC\x1b[25mD');
add('blink-reset-color', '\x1b[5mA\x1b[0;31mB\x1b[31;5mC\x1b[22mD');
add('blink-overline-sgr21', '\x1b[1;5;53mA\x1b[21mB');
add('attribute-colon-controls', '\x1b[5:9;53:2mA\x1b[25:1;55:1mB\x1b[5;53mC\x1b[0:1mD\x1b[1;5;53mE\x1b[21:1mF');
add('attribute-saved-pending', '\x1b[5;53m12345678\x1b7\r\x1b[0mA\x1b8B', 8, 3);
add('overline-set-clear', '\x1b[53mA\x1b[55mB');
add('overline-reset-order', '\x1b[53;0mA\x1b[0;53mB\x1b[55;53mC');
add('attribute-color-arguments', '\x1b[38;5;53mA\x1b[48;2;5;53;55mB\x1b[38:2::53:5:55mC');
add('blink-overline-saved-cursor', '\x1b[5;53mA\x1b7\x1b[25;55mB\x1b8C');
add('blink-overline-saved-ansi', '\x1b[5;53mA\x1b[s\x1b[0mB\x1b[uC');
add('blink-overline-ris', '\x1b[5;53mA\x1bcB');
add('blink-overline-decstr', '\x1b[5;53mA\x1b[!pB');
add('blink-overline-erase', '\x1b[5;53mABCD\r\x1b[2C\x1b[K');
add('blink-overline-insert-delete', '\x1b[5;53mABCDE\r\x1b[2C\x1b[2@X\x1b[P');
add('blink-overline-scroll', '\x1b[5;53ma\r\nb\r\nc\r\nd\r\ne', 8, 3);
add('blink-overline-wide', '\x1b[5;53m漢字é😀', 8, 3);
add('blink-overline-alt', '\x1b[5;53mN\x1b[?1049hA\x1b[25;55mB\x1b[?1049lC');
add('blink-overline-resize', '\x1b[5;53m0123456789abc', 8, 3, [{resize:[10,4]}]);
add('link-default-underline', '\x1b]8;;https://example.test/a\x1b\\A\x1b]8;;\x1b\\B');
add('link-cancel-underline', '\x1b]8;;https://example.test/a\x1b\\\x1b[24mA\x1b[4:0mB\x1b]8;;\x1b\\C');
add('link-sgr-reset', '\x1b]8;;https://example.test/a\x1b\\A\x1b[0mB\x1b]8;;\x1b\\C');
add('link-saved-current', '\x1b]8;;https://example.test/a\x1b\\A\x1b7\x1b]8;;https://example.test/b\x1b\\B\x1b8C');
add('reverse-disabled', '0123456789\x1b[2;1H\bX', 8, 3);
add('reverse-enabled-cleared', '0123456789\x1b[?45h\x1b[2;1H\bX\x1b[?45l\x1b[2;1H\bY', 8, 3);
add('reverse-hard-newline', 'abcd\r\nef\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('reverse-top-boundary', '0123456789\x1b[?45h\x1b[1;1H\bX', 8, 3);
add('reverse-scroll-top', '0123456789abcdefghijkl\x1b[2;3r\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('reverse-scroll-bottom', '0123456789abcdefghijklmnopqrst\x1b[1;2r\x1b[?45h\x1b[3;1H\bX', 8, 4);
add('reverse-pending-wrap', '12345678\x1b[?45h\bX', 8, 3);
add('reverse-pending-disabled', '12345678\bX', 8, 3);
add('reverse-cub-not-bs', '0123456789\x1b[?45h\x1b[2;1H\x1b[DX', 8, 3);
add('reverse-wide-gap', 'abcdefg漢Z\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('edge-wide-trailer-overwrite', 'abcdef漢Z\x1b[1;7HA\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('reverse-wide-trailer', 'abcdef漢Z\x1b[?45h\x1b[2;1H\bX', 8, 3);
add('reverse-ris', '0123456789\x1b[?45h\x1bc0123456789\x1b[2;1H\bX', 8, 3);
add('reverse-decstr', '0123456789\x1b[?45h\x1b[!p\x1b[2;1H\bX', 8, 3);
add('reverse-alt-roundtrip', '0123456789\x1b[?45h\x1b[?1049h0123456789\x1b[2;1H\bX\x1b[?1049l\x1b[2;1H\bY', 8, 3);
add('reverse-origin', '0123456789abcdefghijkl\x1b[2;3r\x1b[?6;45h\x1b[1;1H\bX', 8, 3);

add('edge-erase-wrapped-end', '0123456789\x1b[?45h\x1b[1;8H\x1b[K\x1b[2;1H\bX', 8, 3);
add('edge-write-wrapped-end', '0123456789\x1b[?45h\x1b[1;8H \x1b[2;1H\bX', 8, 3);
add('edge-clear-wrapped-prev', '0123456789\x1b[?45h\x1b[1;1H\x1b[2K\x1b[2;1H\bX', 8, 3);
add('edge-wrap-resize', '0123456789\x1b[?45h', 8, 3, [{resize:[10,3]},{write:'\x1b[2;1H\bX'}]);
add('edge-wrap-current-clear', '0123456789\x1b[?45h\x1b[2;1H\x1b[K\bX', 8, 3);
add('edge-wrap-hard-lf', '0123456789\x1b[?45h\x1b[1;1H\n\bX', 8, 3);

// Query/metadata expansion. Original Mirror declarations and previous 92 cases stay unchanged.
add('query-da-parameters', '\x1b[c\x1b[0c\x1b[1c\x1b[>c\x1b[>1c\x1b[=c\x1bZ');
add('query-cpr-pending', '12345678\x1b[6n\x1b[?6n', 8, 3);
add('query-cpr-origin', '\x1b[2;3r\x1b[?6h\x1b[2;3H\x1b[6n\x1b[?6n', 8, 4);
add('query-multiple-dsr', '\x1b[5n\x1b[6;5n\x1b[?996;6n\x1b[?6;996n\x1b[?996;996n');
add('query-large-number', '\x1b[65536$p\x1b[?65536$p\x1b[2147483647$p\x1b[2147483648$p');
for (const [name, seq] of [
 ['ansi', [2,4,12,20,999]],
 ['private', [1,3,6,7,8,9,12,25,45,66,67,1000,1002,1003,1004,1005,1006,1015,1016,1048,47,1047,1049,2004,2026,2031,999]]
]) {
 const query=seq.map(n=>'\x1b['+(name==='private'?'?':'')+n+'$p').join('');
 add('query-modes-'+name, query);
 add('query-modes-set-'+name, '\x1b[4h\x1b[?1;6;7;9;12;25;45;66;1004;1006;1016;2004h'+query);
}
add('query-mode-first-only', '\x1b[?25;1$p\x1b[4;12$p\x1b[?25:1$p');
add('query-pixels-first-only', '\x1b[14;16t\x1b[16;14t\x1b[18t\x1b[19t',8,3,[{resize:[10,4]},{write:'\x1b[14t\x1b[16t'}]);
add('query-dcs-status', '\x1bP$qm\x1b\\\x1bP$q"p\x1b\\\x1bP$q"q\x1b\\\x1bP$q q\x1b\\\x1bP$qr\x1b\\\x1bP$qunknown\x1b\\');
add('query-dcs-state', '\x1b[2;3r\x1b[5 q\x1b[1"q\x1b[31;5m\x1bP$q q\x1b\\\x1bP$q"q\x1b\\\x1bP$qr\x1b\\\x1bP$qm\x1b\\',8,4);
add('query-dcs-cancel', '\x1bP$qm\x18\x1bP$qm\x1b\\');
add('query-unanswered-native', '\x1b[>q\x1b[?u\x1b[?4m\x1b[?15n\x1b[?25n\x1b[?26n\x1b[?53n\x1b[?55n\x1b[?56n');
add('query-appearance-lifecycle','\x1b[?2031h',8,3,[{appearance:'dark'},{appearance:'light'},{appearance:'light'},{write:'\x1b[?996n\x1b[?2031l'},{appearance:'dark'},{write:'\x1b[?2031h\x1bc'},{appearance:'light'}]);
add('query-appearance-decstr','\x1b[?2031h\x1b[!p',8,3,[{appearance:'light'}]);
add('query-color-numeric-indices', '\x1b]4;;?;0x1;?;1e1;?;+2;?;-0;?;1.5;?;16;?;bad;?\x07');
add('query-color-many-pairs', '\x1b]4;'+Array.from({length:24},(_,i)=>(i%16)+';?').join(';')+'\x07');
add('query-color-invalid-setting', '\x1b]10;#ff0000\x07\x1b]10;?\x07\x1b]10;?;?\x07\x1b]4;1;#00ff00;1;?\x07');
add('metadata-title-whitespace', '\x1b]2;  title\t ;part  \x07');
add('metadata-title-stack', '\x1b]2;first\x07\x1b[22t\x1b]2;second\x07\x1b[23t');
add('metadata-title-reset', '\x1b]2;before\x07\x1bc');
add('metadata-progress-reset', '\x1b]9;4;1;42;more\x07\x1bc');
add('metadata-progress-unvalidated', '\x1b]9;4;bad;999;extra\x07');
add('metadata-cwd-invalid-seven', '\x1b]7;file:///tmp/ok\x07\x1b]7;http://host/no\x07');
add('metadata-cwd-invalid-nine', '\x1b]9;9;/tmp/ok\x07\x1b]9;9;relative\x07');
add('metadata-cwd-reset', '\x1b]7;file:///tmp/keep\x07\x1bc');
add('metadata-many-semicolons', '\x1b]2;'+Array.from({length:24},(_,i)=>'part'+i).join(';')+'\x07');


add('query-c1-controls', '\u009bc\u009b6n\u009d10;?\u009c\u0090$qm\u009c');
add('query-osc-cancel', '\x1b]10;?\x18\x1b]11;?\x1a\x1b]12;?\x07');
add('metadata-osc-cancel', '\x1b]2;keep\x07\x1b]2;cancel\x18\x1b]9;4;cancel\x1a');
add('query-32-modes', '\x1b[?'+Array(32).fill('2004').join(';')+'h\x1b[?2004$p');
add('query-2031-at-32', '\x1b[?'+[...Array(31).fill('2004'),'2031'].join(';')+'h',8,3,[{appearance:'light'}]);
add('query-2031-past-32', '\x1b[?'+[...Array(32).fill('2004'),'2031'].join(';')+'h',8,3,[{appearance:'light'}]);
add('query-mouse-transitions', '\x1b[?1000h\x1b[?1002h\x1b[?1000l\x1b[?1002$p\x1b[?1006h\x1b[?1016h\x1b[?1006l\x1b[?1016$p\x1b[?1002;1006h\x1b[!p\x1b[?1002$p\x1b[?1006$p\x1bc\x1b[?1002$p\x1b[?1006$p');
add('query-sync-mode', '\x1b[?2026h\x1b[?2026$pA\x1b[?2026l\x1b[?2026$p');
add('query-protection-reset', '\x1b[1"q\x1b[!p\x1bP$q"q\x1b\\\x1b[1"q\x1b[0m\x1bP$q"q\x1b\\\x1bc\x1bP$q"q\x1b\\');


add('query-palette-update', '\x1b]10;?\x07',8,3,[{palette:'custom'},{write:'\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07\x1b]4;1;?\x07'}]);
add('query-dcs-unicode-body', '\x1bP$qm😀\x1b\\');

add('query-option-lifecycle', '\x1b[20h\x1b[?12h\x1b[!p\x1b[?12$p\x1b[20$p\x1bP$q q\x1b\\\x1bc\x1b[?12$p\x1b[20$p\x1bP$q q\x1b\\A\nB');

add('probe-empty-title-command', '\x1b]2;before\x07\x1b]2\x07');
add('probe-empty-cwd-command', '\x1b]7;file:///tmp/before\x07\x1b]7\x07');
function buffer(b, cols) {
  return {type:b.type,cursorX:b.cursorX,cursorY:b.cursorY,baseY:b.baseY,viewportY:b.viewportY,lines:Array.from({length:b.length}, (_, y) => {
    const line = b.getLine(y);
    return {wrapped:!!line.isWrapped,cells:Array.from({length:cols}, (_, x) => {
      const cell = line.getCell(x);
      return [cell.getChars(),cell.getWidth(),cell.getFgColorMode(),cell.getFgColor(),cell.getBgColorMode(),cell.getBgColor(),...['isBold','isDim','isItalic','isUnderline','isBlink','isInverse','isInvisible','isStrikethrough','isOverline'].map(k => !!cell[k]?.())];
    })};
  })};
}
function state(m) {
  const t = m.term; const links=new LinkObserver(t);
  const activeLinks=Array.from({length:t.buffer.active.length},(_,y)=>Array.from({length:t.cols},(_,x)=>links.hyperlinkAt(y,x)));
  return {unicodeVersion:t.unicode.activeVersion,activeLinks,cols:t.cols,rows:t.rows,active:buffer(t.buffer.active,t.cols),normal:buffer(t.buffer.normal,t.cols),alternate:buffer(t.buffer.alternate,t.cols),modes:t.modes,plainText:m.plainText(),bottom:m.bottomLines(3),logical:m.lastLogicalLines(3),inputModes:m.inputModes()};
}
for (const c of cases) {
  let appearance = 'dark';
  let palette=DEFAULT_THEME;
  const customPalette={...DEFAULT_THEME,foreground:'#AaBbCc',background:'invalid',cursor:'#123456',ansi:DEFAULT_THEME.ansi.map((c,i)=>i===1?'#AbCdEf':c)};
  const m = new XtermMirror(c.cols,c.rows,c.scrollback,()=>palette,()=>appearance);
  const responses=[];m.onResponse(s=>responses.push(s));
  for (const op of c.ops) {
    if ('write' in op) await new Promise(done=>m.write(op.write,done));
    if (op.resize) m.resize(...op.resize);
    if (op.appearance) {appearance=op.appearance;m.notifyAppearanceMayHaveChanged();}
    if (op.palette) palette=customPalette;
  }
  await m.flush();
  const snapshot=m.serialize(c.scrollback), historyAnsi=m.historyAnsi();
  const replay=new XtermMirror(m.term.cols,m.term.rows,c.scrollback,()=>DEFAULT_THEME,()=>appearance);
  await new Promise(done=>replay.write('\x1bc'+snapshot.text,done));
  c.expected={state:state(m),title:m.title(),progress:m.progress(),cwd:m.cwdHint(),responses,snapshot,historyAnsi,replayed:state(replay)};
  const tuiWidth=new XtermMirror(c.cols,c.rows,c.scrollback,()=>DEFAULT_THEME,()=>appearance);
  applyUnicode.call({term:tuiWidth.term});
  for(const op of c.ops){if('write' in op)await new Promise(done=>tuiWidth.write(op.write,done));if(op.resize)tuiWidth.resize(...op.resize);}
  await tuiWidth.flush();
  c.expected.tuiWidthOnly={note:'Original TUI Unicode11 initialization only; Mirror wrapper for state observation. Does not emulate TUI image filter, snapshot lifecycle or response forwarding.',state:state(tuiWidth)};
  m.dispose();replay.dispose();tuiWidth.dispose();
}
const blinkProof=cases.find(c=>c.name==='blink-set-clear').expected.state.active.lines[0].cells;
assert.equal(blinkProof[0][0],'A');assert.equal(blinkProof[0][10],true);assert.equal(blinkProof[1][10],false);
const linkProof=cases.find(c=>c.name==='link-default-underline').expected.state;
assert.equal(linkProof.activeLinks[0][0],'https://example.test/a');assert.equal(linkProof.active.lines[0].cells[0][0],'A');assert.equal(linkProof.active.lines[0].cells[0][9],true);assert.equal(linkProof.active.lines[0].cells[1][0],'B');assert.equal(linkProof.active.lines[0].cells[1][9],false);
const sha = s => createHash('sha256').update(s).digest('hex');
const data={head:git('rev-parse','HEAD'),node:process.version,typescript:ts.version,packages:{headless:require('@xterm/headless/package.json').version,serialize:require('@xterm/addon-serialize/package.json').version},sources:Object.fromEntries(paths.map((p,i)=>[p,sha(texts[i])])),extraction:{declarations:declarations.map(sha),hyperlinkMethodHash:sha(hyperlink),unicodeInitializationHashes:unicodeStatements.map(sha),note:'Original declaration bodies unchanged; export prefix removed and TS erased. Only headless/serialize/unicode11 and path.win32 loaded. No server entrypoint, pane, PTY or command execution.'},pathCases:['linux','win32'].flatMap(platform=>[
 ...['file:///tmp/a%20b','file://host/C:/Users/u','file://server/share/a','file:///tmp/%FF','http://host/tmp','file://[bad]/x','file:///C:/a/../b','file:///tmp/a%23b'].map(input=>({kind:'osc7',platform,input,expected:parseOsc7(input,platform)})),
 ...['9;/tmp/a #b','9;"/tmp/a b"','9;C:\\Users\\u','9;C:/a/../b','9;\\\\server\\share\\a','9;relative','9;""','9;/tmp/a\u0001b','4;1;42'].map(input=>({kind:'osc9',platform,input,expected:parseOsc9Cwd(input,platform)}))
]),cellFields:['chars','width','fgMode','fg','bgMode','bg','bold','dim','italic','underline','blink','inverse','invisible','strikethrough','overline'],cases};

data.pathCases.push(...['linux','win32'].flatMap(platform=>[
 ...['9;\ufeff/tmp/trim\ufeff','9;\u0085/tmp/no','9;C:\\a\\..\\b\\','9;//server/share/a/../b/','9;\\\\server\\share','9;///server/share','9;"/tmp/quote"','9;/tmp/a\t b'].map(input=>({kind:'osc9',platform,input,expected:parseOsc9Cwd(input,platform)}))
]));
const q=cases.find(c=>c.name==='query-color-many-pairs');assert.equal(q.expected.responses.length,24);
assert.equal(cases.find(c=>c.name==='query-da-parameters').ops[0].write.charCodeAt(0),27);
if(process.argv[4]) {
 const baseline=JSON.parse(await readFile(resolve(process.argv[4]),'utf8'));
 const results=[];
 for(const c of cases){
  const native=baseline.cases.find(n=>n.name===c.name)?.vt100?.observed;
  if(!native?.nativeSnapshot){results.push({name:c.name,error:'native snapshot absent'});continue;}
  const replay=new XtermMirror(native.dimensions[0],native.dimensions[1],c.scrollback);
  await new Promise(done=>replay.write('\x1bc'+native.nativeSnapshot,done));await replay.flush();
  const observed=state(replay);replay.dispose();
  results.push({name:c.name,liveDifferences:Object.keys(c.expected.state).filter(k=>JSON.stringify(c.expected.state[k])!==JSON.stringify(observed[k])),legacyReplayDifferences:Object.keys(c.expected.replayed).filter(k=>JSON.stringify(c.expected.replayed[k])!==JSON.stringify(observed[k]))});
 }
 await writeFile(out,JSON.stringify({note:'Native vt100 built-in state_formatted replayed into original XtermMirror. This is not a proposed compatibility serializer.',sources:data.sources,cases:results},null,2)+'\n');
 console.log('native formatter assessment:',results.filter(r=>!r.error&&r.liveDifferences.length===0).length,'of',results.length,'exact within observer');
} else {
 await writeFile(out,JSON.stringify(data)+'\n');
}
console.log(`terminal oracle: ${cases.length} cases, state/snapshot/history/query/replay`);
