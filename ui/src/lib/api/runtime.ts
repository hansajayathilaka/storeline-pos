// The only place that chooses a concrete transport. Everything else uses `api` from ./client.
import type { DemoControls } from './demo';
import { HttpTransport } from './HttpTransport';
import { MockTransport } from './mock/MockTransport';
import { clearSnapshots } from './mock/persistence';
import { TauriTransport } from './TauriTransport';
import type { Transport } from './transport';

const params =
  typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);

if (params.has('reset')) {
  clearSnapshots();
  localStorage.removeItem('storeline-proto:session');
  localStorage.removeItem('storeline-proto:tabs');
  params.delete('reset');
  const qs = params.toString();
  history.replaceState(null, '', `${location.pathname}${qs ? `?${qs}` : ''}${location.hash}`);
}

/** True inside the Tauri webview (Tauri injects `__TAURI_INTERNALS__` before any page script). */
function inTauriWebview(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Prototype tools: the demo panel, the demo accounts on the login form, the demo
 * reset and the PROTOTYPE badge. On unless `VITE_PROTOTYPE=false`. `.env.tauri` sets
 * it to `false`, so the desktop build shows none of them.
 */
export const prototypeTools: boolean = import.meta.env.VITE_PROTOTYPE !== 'false';

function createTransport(): { transport: Transport; demo: DemoControls | null } {
  // `tauri`: the desktop app (`pnpm -C ui build:tauri`, or any page inside the Tauri window).
  // `http`: `sl-server --dev` behind the Vite `/api` proxy. The mock is the prototype
  // default (and the Firebase preview build).
  if (import.meta.env.VITE_TRANSPORT === 'tauri' || inTauriWebview()) {
    return { transport: new TauriTransport(), demo: null };
  }
  if (import.meta.env.VITE_TRANSPORT === 'http') {
    return { transport: new HttpTransport(), demo: null };
  }
  const mock = new MockTransport();
  return { transport: mock, demo: prototypeTools ? mock : null };
}

const runtime = createTransport();
export const transport: Transport = runtime.transport;
/** Prototype-only controls; `null` once a real transport is wired or `prototypeTools` is off. */
export const demo: DemoControls | null = runtime.demo;
