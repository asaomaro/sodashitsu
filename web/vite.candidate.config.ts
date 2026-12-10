import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

const source = (path: string) => fileURLToPath(new URL(path, import.meta.url));

// This output is private to integration testing; the production Vite config is unchanged.
export default defineConfig({
  root: source('./candidate'),
  plugins: [vue({ template: { compilerOptions: { isCustomElement: tag => tag === 'ask-form' } } })],
  resolve: { alias: [
    { find: /^@sodashitsu\/client-core$/, replacement: source('./adopted/packages/client-core/src/index.ts') },
    { find: /^@sodashitsu\/client-core\/(.*)$/, replacement: source('./adopted/packages/client-core/src/') + '$1' },
    { find: /^@sodashitsu\/protocol$/, replacement: source('./adopted/packages/protocol/src/index.ts') },
  ] },
  build: { outDir: source('./candidate-dist'), emptyOutDir: true, target: 'es2022' },
});
