// Starts a fresh sl-server on a freshly migrated and seeded database, before any test runs.
// The database is rebuilt on every run, so each run starts from the same state (fixtures/seed).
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
  DATA_DIR,
  E2E_BASE_URL,
  E2E_PORT,
  PID_FILE,
  REPO_ROOT,
  RUN_DIR,
  SEED_FIXTURE,
  SERVER_OUT,
  SL_CLI,
  SL_SERVER,
  UI_DIST,
} from './config';
import { killServer, waitForHealth } from './server';

export default async function globalSetup(): Promise<void> {
  if (existsSync(PID_FILE)) {
    // A run that was killed before its teardown left a server behind: stop it first.
    killServer(Number(readFileSync(PID_FILE, 'utf8')));
    rmSync(PID_FILE, { force: true });
  }
  if (await isUp()) {
    throw new Error(
      `Port ${E2E_PORT} already answers /api/health. Stop that server and run again.`,
    );
  }
  for (const bin of [SL_SERVER, SL_CLI]) {
    if (!existsSync(bin))
      throw new Error(
        `${bin} is missing. Run \`pnpm -C ui e2e:real\` (it builds the binaries) or \`cargo build -p sl-server -p sl-cli\`.`,
      );
  }
  if (!existsSync(`${UI_DIST}/index.html`))
    throw new Error('ui/dist is missing. Run `pnpm -C ui build` first.');

  rmSync(RUN_DIR, { recursive: true, force: true });
  mkdirSync(DATA_DIR, { recursive: true });
  const db = `${DATA_DIR}/shop.db`;
  const opts = { cwd: REPO_ROOT, stdio: 'pipe' as const, encoding: 'utf8' as const };
  execFileSync(SL_CLI, ['migrate', '--db', db], opts);
  execFileSync(
    SL_CLI,
    ['seed', '--db', db, '--fixture', SEED_FIXTURE, '--profile', 'demo', '--allow-demo-users'],
    opts,
  );

  // stdout and stderr go to a file, not a pipe: the server must never block on a full pipe.
  const out = openSync(SERVER_OUT, 'a');
  const child = spawn(
    SL_SERVER,
    ['--dev', '--data-dir', DATA_DIR, '--ui-dir', UI_DIST, '--bind', `127.0.0.1:${E2E_PORT}`],
    { cwd: REPO_ROOT, detached: true, stdio: ['ignore', out, out] },
  );
  closeSync(out);
  if (child.pid === undefined) throw new Error('sl-server did not start');
  writeFileSync(PID_FILE, String(child.pid));
  child.unref();
  await waitForHealth(E2E_BASE_URL, () => child.exitCode !== null);
}

async function isUp(): Promise<boolean> {
  try {
    const r = await fetch(`${E2E_BASE_URL}/api/health`);
    return r.ok;
  } catch {
    return false;
  }
}
