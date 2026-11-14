import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { join, resolve, win32 } from 'node:path';
import assert from 'node:assert/strict';
import { checkOutputBoundary } from '/workspaces/sodashiitsu-rust/tools/compat/output.mjs';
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

const child = `import {createRequire} from 'node:module'; import {win32} from 'node:path';
const require=createRequire(${JSON.stringify(join(ref,'packages/server/package.json'))});
const xtermHeadless=require('@xterm/headless'),xtermAddonSerialize=require('@xterm/addon-serialize');
const Unicode11Addon=createRequire(${JSON.stringify(join(ref,'packages/tui/package.json'))})('@xterm/addon-unicode11').Unicode11Addon;
${erased}
const n=Number(process.argv[2]);const sessions=[];const input=('x'.repeat(120)+'\\r\\n').repeat(6000);
for(let i=0;i<n;i++){const m=new XtermMirror(132,43,5000);await new Promise(done=>m.write(input,done));await m.flush();if(m.term.buffer.normal.baseY!==5000)throw Error('history');sessions.push(m);}
if(global.gc){global.gc();global.gc();}
console.log('READY',sessions.length,sessions[0].term.buffer.normal.baseY,Buffer.byteLength(input));
process.stdin.once('data',()=>{for(const m of sessions)m.dispose();});process.stdin.resume();
`;
await writeFile(out,child);
