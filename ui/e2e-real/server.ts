// Process helpers for the real sl-server started by global-setup and stopped by global-teardown.
import { readFileSync } from 'node:fs';
import { SERVER_OUT } from './config';

/** Polls GET /api/health until it answers 200. Fails after `timeoutMs` or when the process has exited. */
export async function waitForHealth(
  baseUrl: string,
  exited: () => boolean,
  timeoutMs = 30_000,
): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (exited()) throw new Error(`sl-server exited before it answered /api/health.\n${tail()}`);
    try {
      const r = await fetch(`${baseUrl}/api/health`);
      if (r.ok) return;
    } catch {
      // not listening yet
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  throw new Error(
    `sl-server did not answer ${baseUrl}/api/health within ${timeoutMs} ms.\n${tail()}`,
  );
}

/** Stops the server's process group (it was started detached). A process that already exited is fine. */
export function killServer(pid: number): void {
  if (!Number.isInteger(pid) || pid <= 0) return;
  try {
    process.kill(-pid, 'SIGTERM');
  } catch {
    try {
      process.kill(pid, 'SIGTERM');
    } catch {
      // already exited
    }
  }
}

function tail(): string {
  try {
    return readFileSync(SERVER_OUT, 'utf8').split('\n').slice(-40).join('\n');
  } catch {
    return '(no server output)';
  }
}
