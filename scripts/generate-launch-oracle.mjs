// Run with Node >= 26 against the explicitly selected, unmodified reference checkout.
import { readFile, writeFile, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
const root = resolve(process.argv[2]);
const output = resolve(process.argv[3]);
const names = ['packages/server/src/extensions/extensionLaunch.ts', 'packages/server/src/session/paneEnv.ts', 'packages/server/src/extensions/ExtensionHost.ts', 'packages/client-core/src/node/pluginPackage.ts'];
const sha = x => createHash('sha256').update(x).digest('hex');
const sources = await Promise.all(names.map(async path => ({ path, sha256: sha(await readFile(join(root,path))) })));
const source = await readFile(join(root,names[0]),'utf8');
const adapted = source.replace('"../session/paneEnv.js"', JSON.stringify(pathToFileURL(join(root,names[1])).href));
if (adapted === source) throw new Error('import adaptation failed');
const temp = await mkdtemp(join(tmpdir(),'soda-launch-oracle-'));
try {
  await writeFile(join(temp,'oracle.ts'), adapted);
  const { buildExtensionEnv, EXTENSION_ENV_DROPPED } = await import(pathToFileURL(join(temp,'oracle.ts')).href);
  const cases=[];
  for (const scope of ['user','project']) for (const path of [null,'', '.', 'relative:.:', '/usr/bin:/bin', ':/a:relative:/b::/a/../b:/日本語']) for (const rootValue of [null, '/project']) for (const url of [null,'','http://127.0.0.1:4000']) {
    const base = Object.fromEntries(EXTENSION_ENV_DROPPED.map(key=>[key,'stale-'+key]));
    Object.assign(base,{HOME:'/home/test',LANG:'ja_JP.UTF-8',API_KEY:'synthetic-custom',sodactl_token:'custom-lowercase',Path:'custom-case'});
    if(path!==null) base.PATH=path;
    const context={id:'fixture.extension',scope,root:rootValue,runId:'00000000-0000-4000-8000-000000000001'};
    const expected=buildExtensionEnv(base,context,'linux');
    // Exactly ExtensionHost.startOne's post-builder composition (lines 1031-1032).
    if(url) expected.SODA_SERVER_URL=url;
    cases.push({base,context,serverUrl:url,expected});
  }
  const provenance={head:execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim(),sources,adaptation:'Only runtime import ../session/paneEnv.js replaced by original paneEnv.ts file URL; Node type stripping. URL composition copied from ExtensionHost.startOne.',adaptedSha256:sha(adapted),node:process.version,cases};
  await writeFile(output,JSON.stringify(provenance,null,2)+'\n');
  process.stdout.write(`${cases.length} synthetic POSIX environment cases\n`);
} finally { await rm(temp,{recursive:true,force:true}); }
