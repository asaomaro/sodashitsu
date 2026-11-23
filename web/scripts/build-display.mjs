import { createHash } from 'node:crypto';
import { build } from 'vite';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { resolve, dirname } from 'node:path';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
async function bundle(mode) {
  const result = await build({ root, configFile: false, logLevel: 'warn',
    build: { target: 'es2022', copyPublicDir: false, sourcemap: false, write: false,
      lib: { entry: resolve(root, `src/display-frame/entry-${mode}.ts`), name: `SodaDisplay${mode}`, formats: ['iife'] },
    },
  });
  const builds = Array.isArray(result) ? result : [result];
  if (builds.length !== 1 || !('output' in builds[0]) || builds[0].output.length !== 1 || builds[0].output[0].type !== 'chunk') throw Error('display must be one self-contained bundle');
  const chunk = builds[0].output[0];
  if (chunk.imports.length || chunk.dynamicImports.length) throw Error('display bundle must not load chunks');
  return chunk.code;
}
const marker = '<!--FIXED_BRIDGE-->';
function fixedPage(template, bundle) {
  if (template.split(marker).length !== 2) throw Error('expected one fixed bridge marker');
  // The browser hashes the script after normalizing newlines in the HTML.
  const code = bundle.replace(/\r\n?/g, '\n').replace(/<\/script/gi, '<\\/script');
  return { page: template.replace(marker, () => '<script>' + code + '</script>'), code };
}
const [staticCode, scriptCode] = await Promise.all([bundle('static'), bundle('script')]);
const staticBridge = fixedPage(await readFile(resolve(root, 'src/display-frame/pages/static.html'), 'utf8'), staticCode);
const scriptBridge = fixedPage(await readFile(resolve(root, 'src/display-frame/pages/script.html'), 'utf8'), scriptCode);
const staticHash = createHash('sha256').update(staticBridge.code, 'utf8').digest('base64');
await mkdir(resolve(root, 'dist/display'), { recursive: true });
await writeFile(resolve(root, 'dist/display/static.html'), staticBridge.page);
await writeFile(resolve(root, 'dist/display/static.sha256'), staticHash);
await writeFile(resolve(root, 'dist/display/script.html'), scriptBridge.page);
