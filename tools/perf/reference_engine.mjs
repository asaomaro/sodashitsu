// Prepare plain JavaScript outside the measured process; never load the server entrypoint.
import assert from 'node:assert/strict';
import { readFile, writeFile, realpath, access } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { join, resolve } from 'node:path';
import { checkOutputBoundary } from '../compat/output.mjs';
import { moduleImports } from './engine_module_imports.mjs';

const [reference, childPath, manifestPath] = process.argv.slice(2);
assert(reference && childPath && manifestPath, 'reference child manifest required');
const ref = await realpath(reference), out = resolve(childPath), manifest = resolve(manifestPath);
assert.notEqual(out, manifest);
for (const path of [out, manifest]) {
  await checkOutputBoundary(ref, path);
  try { await access(path); throw new Error('output already exists: ' + path); }
  catch (error) { if (error.code !== 'ENOENT') throw error; }
}
const sha = value => createHash('sha256').update(value).digest('hex');
const expected = JSON.parse(await readFile(new URL('../compat/terminal/query-metadata-sources.json', import.meta.url)));
const git = (...args) => execFileSync('git', ['-C', ref, ...args], { encoding: 'utf8' }).trim();
assert.equal(git('rev-parse', 'HEAD'), expected.head);
assert.equal(git('status', '--porcelain', '--untracked-files=no'), '');
for (const [path, hash] of Object.entries(expected.files)) {
  assert.equal(sha(await readFile(join(ref, path))), hash, path);
}
const require = createRequire(join(ref, 'packages/server/package.json'));
const ts = createRequire(join(ref, 'package.json'))('typescript');
const bundle = require.resolve('@xterm/headless');
assert.equal(sha(await readFile(bundle)), expected.bundle_sha256);
assert.equal(sha(await readFile(bundle + '.map')), expected.map_sha256);
const paths = ['packages/server/src/terminal/Mirror.ts', 'packages/server/src/terminal/cellPixels.ts', 'packages/protocol/src/theme.ts'];
const texts = await Promise.all(paths.map(path => readFile(join(ref, path), 'utf8')));
const trees = texts.map((text, i) => ts.createSourceFile(paths[i], text, ts.ScriptTarget.Latest, true));
const declarations = [];
const helpers = new Set(['appearanceReport', 'hexToXtermRgb', 'parseOsc7', 'parseOsc9Cwd', 'sanitizeOsc']);
for (const node of trees[0].statements) {
  if ((ts.isClassDeclaration(node) && node.name?.text === 'XtermMirror') ||
      (ts.isFunctionDeclaration(node) && helpers.has(node.name?.text))) declarations.push(node.getText(trees[0]));
}
assert.equal(declarations.length, 6);
for (let i = 0; i < trees.length; i++) for (const node of trees[i].statements) {
  const names = i === 0 ? ['DRAIN_LOW_WATERMARK'] : i === 1 ? ['CELL_PIXELS'] : ['DEFAULT_THEME', 'DEFAULT_THEME_NAME', 'THEME_APPEARANCE'];
  if ((ts.isVariableStatement(node) && node.declarationList.declarations.some(d => names.includes(d.name.getText(trees[i])))) ||
      (i === 1 && ts.isFunctionDeclaration(node) && node.name?.text === 'windowPixels')) declarations.push(node.getText(trees[i]));
}
const plain = ts.transpileModule(declarations.map(text => text.replace(/^export\s+/, '')).join('\n'), {
  compilerOptions: { target: ts.ScriptTarget.ES2024, module: ts.ModuleKind.ESNext },
}).outputText;
const tuiRequire = createRequire(join(ref, 'packages/tui/package.json'));
const packageArtifacts = {};
for (const [name, loader] of [['@xterm/headless', require], ['@xterm/addon-serialize', require], ['@xterm/addon-unicode11', tuiRequire]]) {
  const entry = loader.resolve(name);
  packageArtifacts[name] = {
    version: loader(name + '/package.json').version,
    resolvedEntry: entry, sha256: sha(await readFile(entry)),
  };
}
const richLine = '\x1b[38;2;12;34;56m\x1b]8;id=shared;https://example.test/\x1b\\e\u0301漢字 LINK\x1b[0m\x1b]8;;\x1b\\\r\n';
const source = `// Generated frozen declarations; source and license provenance are in the adjacent manifest.
import {createRequire} from 'node:module';
import {win32} from 'node:path';
import {createInterface} from 'node:readline';
${moduleImports(join(ref, 'packages/server/package.json'), packageArtifacts)}
${plain}
const [count,profile,state]=process.argv.slice(2);
const panes=Number(count);
if(!['1','9','32'].includes(count)||!['6','11'].includes(profile)||!['empty','history','rich'].includes(state))throw Error('invalid scenario');
const rich=${JSON.stringify(richLine)};
const input=state==='history'?('x'.repeat(120)+'\\r\\n').repeat(6000):state==='rich'?rich.repeat(6000):'';
const sessions=[];
for(let i=0;i<panes;i++){
 const m=new XtermMirror(132,43,5000);
 if(profile==='11'){
  const {Unicode11Addon}=require(unicode11Entry);
  m.term.loadAddon(new Unicode11Addon());m.term.unicode.activeVersion='11';
 }
 if(input)await new Promise(done=>m.write(input,done));
 await m.flush();sessions.push(m);
}
const histories=sessions.map(m=>m.term.buffer.normal.baseY);
const firstLine=sessions[0].term.buffer.normal.getLine(0).translateToString(true);
const normal=sessions[0].term.buffer.normal;
console.log(JSON.stringify({schemaVersion:2,implementation:'reference',panes,profile:Number(profile),state,columns:132,rows:43,scrollback:5000,histories,inputBytes:Buffer.byteLength(input),firstLine,cursor:[normal.cursorX,normal.cursorY],alternateActive:sessions[0].term.buffer.active.type==='alternate'}));
const control=createInterface({input:process.stdin});
control.on('line',line=>{
 if(line==='gc'){global.gc();global.gc();console.log(JSON.stringify({phase:'postGC'}));}
 else if(line==='exit'){for(const m of sessions)m.dispose();control.close();process.stdin.pause();}
 else {console.error('invalid control');process.exitCode=2;control.close();process.stdin.pause();}
});
control.on('close',()=>{for(const m of sessions)m.dispose();});
`;
const record = {
  schemaVersion: 1, kind: 'prepared-terminal-reference', head: expected.head,
  sources: expected.files, bundleSha256: expected.bundle_sha256, mapSha256: expected.map_sha256,
  declarationSha256: declarations.map(sha), artifactSha256: sha(source), childPath: out,
  sourceLicense: 'Original repository license; @xterm packages retain their installed MIT licenses. No server entrypoint executed.',
  node: process.version, typescript: ts.version,
  packages: { headless: require('@xterm/headless/package.json').version, serialize: require('@xterm/addon-serialize/package.json').version },
  profile11: 'Mirror plus Unicode11Addon; width proxy, not a product TUI process',
  packageArtifacts,
};
await writeFile(out, source, { flag: 'wx' });
await writeFile(manifest, JSON.stringify(record, null, 2) + '\n', { flag: 'wx' });
console.log('reference engine prepared; compiler process must exit before measurement');
