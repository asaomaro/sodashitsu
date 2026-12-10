import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vitest/config';
import vue from '@vitejs/plugin-vue';

const source = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const adoptedAliases = [
  { find: /^@sodashitsu\/client-core$/, replacement: source('./adopted/packages/client-core/src/index.ts') },
  { find: /^@sodashitsu\/client-core\/(.*)$/, replacement: source('./adopted/packages/client-core/src/') + '$1' },
  { find: /^@sodashitsu\/protocol$/, replacement: source('./adopted/packages/protocol/src/index.ts') },
];

export default defineConfig({
  plugins: [vue({ template: { compilerOptions: { isCustomElement: tag => tag === 'ask-form' } } })],
  resolve: { alias: adoptedAliases },
  build: {
    target: 'es2022',
    copyPublicDir: false,
    sourcemap: false,
    cssCodeSplit: false,
    rolldownOptions: {
      output: {
        codeSplitting: false,
        entryFileNames: 'assets/app.js',
        assetFileNames: info => (info.names.some(n => n.endsWith('.css')) ? 'assets/app.css' : 'assets/[name][extname]'),
      },
    },
  },
  test: {
    include: ['tests/*.test.ts', 'candidate/*.test.ts'],
    environment: 'node',
    alias: adoptedAliases,
  },
});
