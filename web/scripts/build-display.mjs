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
const staticCode = await bundle('static'), scriptCode = await bundle('script');
const staticPage = await readFile(resolve(root, 'src/display-frame/pages/static.html'), 'utf8');
const template = await readFile(resolve(root, 'src/display-frame/pages/script.html'), 'utf8');
const marker = '<!--FIXED_BRIDGE-->';
if (template.split(marker).length !== 2) throw Error('expected one fixed bridge marker');
const scriptPage = template.replace(marker, () => `<script>${scriptCode.replace(/<\/script/gi, '<\\/script')}</script>`);
await mkdir(resolve(root, 'dist/display'), { recursive: true });
await writeFile(resolve(root, 'dist/assets/display-static.js'), staticCode);
await writeFile(resolve(root, 'dist/display/static.html'), staticPage);
await writeFile(resolve(root, 'dist/display/script.html'), scriptPage);
