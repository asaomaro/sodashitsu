import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vitest/config';
import vue from '@vitejs/plugin-vue';
export default defineConfig({
  plugins: [vue()],
  build: { target: 'es2022', copyPublicDir: false, sourcemap: false,
    rolldownOptions: { output: { entryFileNames: 'assets/app.js', chunkFileNames: 'assets/[name].js', assetFileNames: 'assets/app.[ext]' } },
  },
  test: {
    include: ['tests/*.test.ts'], environment: 'node',
    alias: [
      { find: /^@sodashitsu\/client-core$/, replacement: fileURLToPath(new URL('./adopted/packages/client-core/src/index.ts', import.meta.url)) },
      { find: /^@sodashitsu\/client-core\/(.*)$/, replacement: fileURLToPath(new URL('./adopted/packages/client-core/src/', import.meta.url)) + '$1' },
      { find: /^@sodashitsu\/protocol$/, replacement: fileURLToPath(new URL('./adopted/packages/protocol/src/index.ts', import.meta.url)) },
    ],
  },
});
