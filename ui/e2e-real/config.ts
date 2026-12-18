// Shared settings of the real-backend E2E harness (see docs/04-plan/dev-environment.md §E2E).
// Node only: this file is imported by the Playwright config, global setup and teardown, never by the app.
import { fileURLToPath } from 'node:url';
import path from 'node:path';

/** Port of the throw-away sl-server the suite starts. Not the dev port (8787) and not Vite (5173). */
export const E2E_PORT = 8799;
export const E2E_BASE_URL = `http://127.0.0.1:${E2E_PORT}`;

/** The repository root (ui/ is one level below it). */
export const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
/** Cargo's target dir. CARGO_TARGET_DIR overrides it, as it does for cargo itself. */
export const TARGET_DIR = process.env.CARGO_TARGET_DIR ?? path.join(REPO_ROOT, 'target');
/** Everything the harness writes lives under here: the database, logs, reports and traces. */
export const RUN_DIR = path.join(TARGET_DIR, 'e2e-real');
export const DATA_DIR = path.join(RUN_DIR, 'data');
/** Server stdout and stderr of the run (the server's own file log is copied to SERVER_LOGS). */
export const SERVER_OUT = path.join(RUN_DIR, 'server.out');
/** The server's file logs (server.log.<date>), copied out of the data dir before the data dir is removed. */
export const SERVER_LOGS = path.join(RUN_DIR, 'server-logs');
export const PID_FILE = path.join(RUN_DIR, 'server.pid');
/**
 * The first-run spec's own server: a migrated but unseeded database, so `app_status` says set-up is
 * required (what a customer sees on a fresh install). Its own port and data dir; never the seeded run.
 */
export const FRESH_PORT = 8800;
export const FRESH_BASE_URL = `http://127.0.0.1:${FRESH_PORT}`;
export const FRESH_DATA_DIR = path.join(RUN_DIR, 'fresh-data');
export const FRESH_PID_FILE = path.join(RUN_DIR, 'fresh-server.pid');
export const FRESH_OUT = path.join(RUN_DIR, 'fresh-server.out');
export const UI_DIST = path.join(REPO_ROOT, 'ui', 'dist');
export const SEED_FIXTURE = path.join(REPO_ROOT, 'fixtures', 'seed', 'storeline-seed.v1.json');
export const SL_SERVER = path.join(
  TARGET_DIR,
  'debug',
  process.platform === 'win32' ? 'sl-server.exe' : 'sl-server',
);
export const SL_CLI = path.join(
  TARGET_DIR,
  'debug',
  process.platform === 'win32' ? 'sl-cli.exe' : 'sl-cli',
);

/** Demo users of the seed profile `demo` (fixtures/seed, --allow-demo-users). Their PINs are fixed. */
export const DEMO_USERS = {
  owner: { code: 'OWNER', pin: '1111', name: 'Demo Owner' },
  manager: { code: 'MGR', pin: '2222' },
  cashier: { code: 'CASH', pin: '3333', name: 'Kasun' },
  storeman: { code: 'STORE', pin: '4444', name: 'Ranjith' },
  accountant: { code: 'ACC', pin: '5555' },
} as const;
