// The only place that chooses a concrete transport. Everything else uses `api` from ./client.
import type { DemoControls } from './demo';
import { MockTransport } from './mock/MockTransport';
import { clearSnapshots } from './mock/persistence';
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

function createTransport(): { transport: Transport; demo: DemoControls | null } {
  // Only the mock exists in this prototype; VITE_TRANSPORT is reserved for Tauri/HTTP.
  const mock = new MockTransport();
  return { transport: mock, demo: mock };
}

const runtime = createTransport();
export const transport: Transport = runtime.transport;
/** Prototype-only controls; `null` once a real transport is wired (tree-shaken with VITE_PROTOTYPE). */
export const demo: DemoControls | null = runtime.demo;
