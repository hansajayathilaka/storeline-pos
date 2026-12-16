// The only place that chooses a concrete transport. Everything else uses `api` from ./client.
// Real backends (http, tauri) go through the bridge, which translates UI commands to sl-contract.
import type { DemoControls } from './demo';
import { BridgeTransport, HttpBridgeTransport } from './bridge/BridgeTransport';
import { HttpTransport } from './HttpTransport';
import { TauriTransport } from './TauriTransport';
import type { Transport } from './transport';

/**
 * The mock is available in development and when a build asks for it (`VITE_TRANSPORT=mock`). In a
 * production build with any other transport this is a build-time `false`: the branch below folds
 * away with its dynamic imports, so the mock and its seed data stay out of the bundle.
 */
const mockAllowed = !import.meta.env.PROD || import.meta.env.VITE_TRANSPORT === 'mock';

/** True inside the Tauri webview (Tauri injects `__TAURI_INTERNALS__` before any page script). */
function inTauriWebview(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Prototype tools: the demo panel, the demo accounts on the login form, the demo
 * reset and the PROTOTYPE badge. On unless `VITE_PROTOTYPE=false`. `.env.production` and
 * `.env.tauri` set it to `false`, so the shipped builds show none of them.
 */
export const prototypeTools: boolean = import.meta.env.VITE_PROTOTYPE !== 'false';

/**
 * Which transport the app uses (the only place that chooses one):
 * - `tauri` (desktop, `.env.tauri`) or any page inside the Tauri window: the Rust command
 *   layer, through the bridge.
 * - `http` (web archive, `.env.production`, same-origin `/api`; `pnpm -C ui dev` with
 *   `VITE_TRANSPORT=http` uses the Vite proxy to `sl-server --dev`): the HTTP transport, through the bridge.
 * - `mock`: the in-memory prototype backend, with its demo controls. Only when asked for
 *   (`VITE_TRANSPORT=mock`), and by default in development.
 *
 * A production build with no `VITE_TRANSPORT` at all uses `http`, never the mock.
 */
export function selectTransport(
  configured: string | undefined,
  inTauri: boolean,
  production: boolean,
): 'mock' | 'tauri' | 'http' {
  if (configured === 'mock') return 'mock';
  if (configured === 'tauri' || (inTauri && configured !== 'http')) return 'tauri';
  if (configured === 'http') return 'http';
  return production ? 'http' : 'mock';
}

async function createRuntime(): Promise<{ transport: Transport; demo: DemoControls | null }> {
  const kind = selectTransport(
    import.meta.env.VITE_TRANSPORT,
    inTauriWebview(),
    import.meta.env.PROD,
  );
  if (kind === 'tauri') {
    return { transport: new BridgeTransport(new TauriTransport()), demo: null };
  }
  if (kind === 'http') {
    return { transport: new HttpBridgeTransport(new HttpTransport()), demo: null };
  }
  if (mockAllowed) {
    const { clearSnapshots } = await import('./mock/persistence');
    const { MockTransport } = await import('./mock/MockTransport');
    applyPrototypeReset(clearSnapshots);
    const mock = new MockTransport();
    return { transport: mock, demo: prototypeTools ? mock : null };
  }
  throw new Error('The mock transport is not part of this build');
}

/** `?reset` on the URL clears the mock's saved data (prototype only). */
function applyPrototypeReset(clearSnapshots: () => void): void {
  const params =
    typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);
  if (!params.has('reset')) return;
  clearSnapshots();
  localStorage.removeItem('storeline-proto:session');
  localStorage.removeItem('storeline-proto:tabs');
  params.delete('reset');
  const qs = params.toString();
  history.replaceState(null, '', `${location.pathname}${qs ? `?${qs}` : ''}${location.hash}`);
}

const runtime = await createRuntime();
export const transport: Transport = runtime.transport;
/** Prototype-only controls; `null` once a real transport is wired or `prototypeTools` is off. */
export const demo: DemoControls | null = runtime.demo;
