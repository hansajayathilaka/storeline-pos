import type { LatencyProfile } from '../demo';
import type { CommandName } from '../types';

const WRITE =
  /_(create|update|deactivate|reset_secret|post|void|print|save_draft|new_draft|save|approve)$/;

export function isWrite(cmd: CommandName): boolean {
  return WRITE.test(cmd);
}

/** Reads 40–120 ms, writes 150–250 ms (plan §7); `slow` is 1.5 s; `zero` is for tests. */
export function latencyMs(
  cmd: CommandName,
  profile: LatencyProfile,
  rnd: () => number = Math.random,
): number {
  if (profile === 'zero') return 0;
  if (profile === 'slow') return 1500;
  return isWrite(cmd) ? 150 + Math.floor(rnd() * 100) : 40 + Math.floor(rnd() * 80);
}
