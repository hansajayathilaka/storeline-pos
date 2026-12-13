import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface BackupKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  run: () => void;
  backupNow: () => void;
  verify: () => void;
}

/** Backup history keys (plan §5, S45). */
export function backupKeys(a: BackupKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'home', handler: () => (a.first(), true) },
    { keys: 'end', handler: () => (a.last(), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.backupNow(), true), legend: 'legend.backupNow' },
    { keys: 'f7', handler: () => (a.verify(), true), legend: 'legend.verify' },
  ];
}
