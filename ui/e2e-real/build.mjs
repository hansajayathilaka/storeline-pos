// Builds what the real-backend suite runs against: the production UI (`ui/dist`, VITE_TRANSPORT=http
// from .env.production) and the sl-server / sl-cli binaries. Set E2E_SKIP_BUILD=1 to reuse them.
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const uiDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = path.resolve(uiDir, '..');

if (process.env.E2E_SKIP_BUILD === '1') {
  console.log('e2e:real: E2E_SKIP_BUILD=1, reusing ui/dist and target/debug binaries');
  process.exit(0);
}
const steps = [
  { cwd: uiDir, cmd: 'pnpm', args: ['build'] },
  { cwd: repoRoot, cmd: 'cargo', args: ['build', '-p', 'sl-server', '-p', 'sl-cli', '--locked'] },
];
for (const step of steps) {
  console.log(`e2e:real: ${step.cmd} ${step.args.join(' ')}`);
  const r = spawnSync(step.cmd, step.args, {
    cwd: step.cwd,
    stdio: 'inherit',
    shell: process.platform === 'win32',
  });
  if (r.status !== 0) process.exit(r.status ?? 1);
}
