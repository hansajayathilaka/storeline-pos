import { loadEnv } from 'vite';
import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * Re-evaluates runtime.ts with the given build-time environment (Vite inlines these in a
 * build). The transport classes are imported after the reset, from the same fresh module
 * graph, so `instanceof` compares like with like.
 */
async function runtimeWith(env: { VITE_TRANSPORT?: string; VITE_PROTOTYPE?: string }) {
  vi.resetModules();
  for (const [key, value] of Object.entries(env)) vi.stubEnv(key, value ?? '');
  const rt = await import('./runtime');
  const { HttpTransport } = await import('./HttpTransport');
  const { MockTransport } = await import('./mock/MockTransport');
  const { TauriTransport } = await import('./TauriTransport');
  return { rt, HttpTransport, MockTransport, TauriTransport };
}

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

describe('runtime: transport and prototype tools (.env.tauri, .env.production)', () => {
  it('desktop build (VITE_TRANSPORT=tauri, VITE_PROTOTYPE=false): Tauri transport, no prototype tools', async () => {
    const { rt, TauriTransport } = await runtimeWith({
      VITE_TRANSPORT: 'tauri',
      VITE_PROTOTYPE: 'false',
    });

    expect(rt.transport).toBeInstanceOf(TauriTransport);
    expect(rt.prototypeTools).toBe(false);
    expect(rt.demo).toBeNull();
  });

  it('HTTP build: HTTP transport, no demo controls', async () => {
    const { rt, HttpTransport } = await runtimeWith({
      VITE_TRANSPORT: 'http',
      VITE_PROTOTYPE: 'false',
    });

    expect(rt.transport).toBeInstanceOf(HttpTransport);
    expect(rt.demo).toBeNull();
  });

  it('mock with prototype tools switched off: the mock still runs, but without demo controls', async () => {
    const { rt, MockTransport } = await runtimeWith({
      VITE_TRANSPORT: 'mock',
      VITE_PROTOTYPE: 'false',
    });

    expect(rt.transport).toBeInstanceOf(MockTransport);
    expect(rt.prototypeTools).toBe(false);
    expect(rt.demo).toBeNull();
  });

  it('default prototype build keeps the mock and its demo controls', async () => {
    const { rt, MockTransport } = await runtimeWith({ VITE_TRANSPORT: 'mock' });

    expect(rt.transport).toBeInstanceOf(MockTransport);
    expect(rt.prototypeTools).toBe(true);
    expect(rt.demo).toBe(rt.transport);
  });

  it('production env file switches the prototype tools off (what `vite build` loads)', () => {
    // `pnpm -C ui test` runs from the ui folder, where .env.production lives.
    const env = loadEnv('production', process.cwd(), 'VITE_');

    expect(env.VITE_PROTOTYPE).toBe('false');
  });
});
