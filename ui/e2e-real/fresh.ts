// Starts and stops the first-run spec's server: a freshly migrated, unseeded database on its own port.
// The seeded run (global-setup) is untouched; this server runs only while the first-run spec does.
import { execFileSync, spawn } from 'node:child_process';
import {
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import {
  FRESH_BASE_URL,
  FRESH_DATA_DIR,
  FRESH_OUT,
  FRESH_PID_FILE,
  FRESH_PORT,
  REPO_ROOT,
  SL_CLI,
  SL_SERVER,
  UI_DIST,
} from './config';
import { killServer, waitForHealth } from './server';

export async function startFreshServer(): Promise<void> {
  await stopFreshServer();
  mkdirSync(FRESH_DATA_DIR, { recursive: true });
  const db = `${FRESH_DATA_DIR}/shop.db`;
  // Migrate only: no seed, so there is no Owner yet.
  execFileSync(SL_CLI, ['migrate', '--db', db], {
    cwd: REPO_ROOT,
    stdio: 'pipe',
    encoding: 'utf8',
  });
  const out = openSync(FRESH_OUT, 'a');
  const child = spawn(
    SL_SERVER,
    [
      '--dev',
      '--data-dir',
      FRESH_DATA_DIR,
      '--ui-dir',
      UI_DIST,
      '--bind',
      `127.0.0.1:${FRESH_PORT}`,
    ],
    { cwd: REPO_ROOT, detached: true, stdio: ['ignore', out, out] },
  );
  closeSync(out);
  if (child.pid === undefined) throw new Error('the fresh sl-server did not start');
  writeFileSync(FRESH_PID_FILE, String(child.pid));
  child.unref();
  await waitForHealth(FRESH_BASE_URL, () => child.exitCode !== null);
}

/** Stops the fresh server (if it runs) and removes its database. Safe to call when nothing runs. */
export async function stopFreshServer(): Promise<void> {
  if (existsSync(FRESH_PID_FILE)) {
    killServer(Number(readFileSync(FRESH_PID_FILE, 'utf8')));
    rmSync(FRESH_PID_FILE, { force: true });
    // Let the process exit before its database directory is removed.
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  rmSync(FRESH_DATA_DIR, { recursive: true, force: true });
}
