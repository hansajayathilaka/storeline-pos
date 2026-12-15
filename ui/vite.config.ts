import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const alias = {
  $lib: fileURLToPath(new URL('./src/lib', import.meta.url)),
  $screens: fileURLToPath(new URL('./src/screens', import.meta.url)),
};

export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  // Vitest must load Svelte's browser build, not the server one.
  // Do not pass an empty conditions array in dev: it overrides Vite's defaults
  // and makes Svelte resolve its server build (mount() unavailable).
  resolve: { alias, ...(process.env.VITEST ? { conditions: ['browser'] } : {}) },
  server: {
    // Tauri dev (`pnpm dev:tauri`) loads http://127.0.0.1:5173 (src-tauri/tauri.conf.json devUrl),
    // so the Tauri mode binds IPv4 loopback only. Other modes keep Vite's default host, so
    // the Playwright baseURL (localhost) and `pnpm dev` are unchanged.
    host: mode === 'tauri' ? '127.0.0.1' : undefined,
    port: 5173,
    strictPort: true,
    // `VITE_TRANSPORT=http` dev mode proxies `/api` to `sl-server --dev` so the
    // UI and API are same-origin (CORS stays off; the allow-list is a fallback).
    proxy: {
      '/api': 'http://127.0.0.1:8787',
    },
  },
  // The desktop build (`--mode tauri`, .env.tauri) goes to its own folder so it never
  // replaces the mock build that sl-server embeds from `dist`.
  build: {
    target: 'es2022',
    sourcemap: false,
    outDir: mode === 'tauri' ? 'dist-tauri' : 'dist',
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['./src/test-setup.ts'],
    globals: false,
    restoreMocks: true,
  },
}));
