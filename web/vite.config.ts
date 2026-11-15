import { defineConfig } from 'vitest/config';
import vue from '@vitejs/plugin-vue';
export default defineConfig({
  plugins: [vue()],
  build: { target: 'es2022', copyPublicDir: false, sourcemap: false,
    rolldownOptions: { output: { entryFileNames: 'assets/app.js', chunkFileNames: 'assets/[name].js', assetFileNames: 'assets/app.[ext]' } },
  },
  test: { include: ['tests/*.test.ts'], environment: 'node' },
});
