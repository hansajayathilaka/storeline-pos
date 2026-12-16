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
  const { BridgeTransport, HttpBridgeTransport } = await import('./bridge/BridgeTransport');
  return { rt, HttpTransport, MockTransport, TauriTransport, BridgeTransport, HttpBridgeTransport };
}

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

describe('runtime: transport and prototype tools (.env.tauri, .env.production)', () => {
  it('desktop build (VITE_TRANSPORT=tauri, VITE_PROTOTYPE=false): the bridge over the Tauri transport, no prototype tools', async () => {
    const { rt, BridgeTransport, HttpBridgeTransport, TauriTransport } = await runtimeWith({
      VITE_TRANSPORT: 'tauri',
      VITE_PROTOTYPE: 'false',
    });

    expect(rt.transport).toBeInstanceOf(BridgeTransport);
    expect(rt.transport).not.toBeInstanceOf(HttpBridgeTransport);
    expect(rt.transport).not.toBeInstanceOf(TauriTransport);
    expect(rt.prototypeTools).toBe(false);
    expect(rt.demo).toBeNull();
  });

  it('HTTP build: the bridge over the HTTP transport (token-carrying), no demo controls', async () => {
    const { rt, HttpBridgeTransport } = await runtimeWith({
      VITE_TRANSPORT: 'http',
      VITE_PROTOTYPE: 'false',
    });

    expect(rt.transport).toBeInstanceOf(HttpBridgeTransport);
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

  it('dev with no VITE_TRANSPORT (vitest is not a production build) uses the mock', async () => {
    const { rt, MockTransport } = await runtimeWith({});

    expect(rt.transport).toBeInstanceOf(MockTransport);
  });

  it('production env file selects the real backend and switches the prototype tools off (what `vite build` loads)', () => {
    // `pnpm -C ui test` runs from the ui folder, where .env.production lives.
    const env = loadEnv('production', process.cwd(), 'VITE_');

    expect(env.VITE_TRANSPORT).toBe('http');
    expect(env.VITE_PROTOTYPE).toBe('false');
  });

  it('desktop env file selects the Tauri transport with no prototype tools', () => {
    const env = loadEnv('tauri', process.cwd(), 'VITE_');

    expect(env.VITE_TRANSPORT).toBe('tauri');
    expect(env.VITE_PROTOTYPE).toBe('false');
  });
});

describe('selectTransport: which transport a build uses', () => {
  async function select(configured: string | undefined, inTauri: boolean, production: boolean) {
    vi.resetModules();
    const { selectTransport } = await import('./runtime');
    return selectTransport(configured, inTauri, production);
  }

  it('a production build with no VITE_TRANSPORT uses http, never the mock', async () => {
    expect(await select(undefined, false, true)).toBe('http');
  });

  it('a development build with no VITE_TRANSPORT uses the mock', async () => {
    expect(await select(undefined, false, false)).toBe('mock');
  });

  it('an explicit mock stays the mock, even in production (the Firebase preview build)', async () => {
    expect(await select('mock', false, true)).toBe('mock');
  });

  it('inside the Tauri window the transport is tauri, whatever the env says (except an explicit http)', async () => {
    expect(await select(undefined, true, true)).toBe('tauri');
    expect(await select('mock', true, true)).toBe('mock');
    expect(await select('http', true, true)).toBe('http');
  });
});
