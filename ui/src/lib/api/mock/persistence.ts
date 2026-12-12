import type { DbState } from './db';
import { SEED_VERSION } from './db';

const PREFIX = 'storeline-proto:';
export const SNAPSHOT_KEY = `${PREFIX}v${SEED_VERSION}`;

export function loadSnapshot(): DbState | null {
  try {
    const raw = localStorage.getItem(SNAPSHOT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as DbState;
    return parsed.seed_version === SEED_VERSION ? parsed : null;
  } catch {
    return null;
  }
}

export function saveSnapshot(db: DbState): void {
  try {
    localStorage.setItem(SNAPSHOT_KEY, JSON.stringify(db));
  } catch {
    // Quota or private mode: the demo keeps working from memory.
  }
}

/** Remove every snapshot, including those of older seed versions. */
export function clearSnapshots(): void {
  try {
    const stale: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && /^storeline-proto:v\d+$/.test(k)) stale.push(k);
    }
    stale.forEach((k) => localStorage.removeItem(k));
  } catch {
    // ignore
  }
}

/** Drop snapshots of other seed versions only (automatic reset on a seed change). */
export function dropOldSnapshots(): void {
  try {
    const stale: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && /^storeline-proto:v\d+$/.test(k) && k !== SNAPSHOT_KEY) stale.push(k);
    }
    stale.forEach((k) => localStorage.removeItem(k));
  } catch {
    // ignore
  }
}
