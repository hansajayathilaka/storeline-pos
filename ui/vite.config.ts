import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const alias = {
  $lib: fileURLToPath(new URL('./src/lib', import.meta.url)),
  $screens: fileURLToPath(new URL('./src/screens', import.meta.url)),
};

export default defineConfig({
  plugins: [svelte()],
  // Vitest must load Svelte's browser build, not the server one.
  // Do not pass an empty conditions array in dev: it overrides Vite's defaults
  // and makes Svelte resolve its server build (mount() unavailable).
  resolve: { alias, ...(process.env.VITEST ? { conditions: ['browser'] } : {}) },
  server: { port: 5173, strictPort: true },
  build: { target: 'es2022', sourcemap: false },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['./src/test-setup.ts'],
    globals: false,
    restoreMocks: true,
  },
});
