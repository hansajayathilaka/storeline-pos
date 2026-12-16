import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface BackupKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  run: () => void;
  backupNow: () => void;
  verify: () => void;
  settings: () => void;
  integrity: () => void;
  maintenance: () => void;
  testRestore: () => void;
  restore: () => void;
}

/** Backup screen keys (plan §5, S45; F20 §4). Restore keys are Owner only; the screen hides them otherwise. */
export function backupKeys(a: BackupKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'home', handler: () => (a.first(), true) },
    { keys: 'end', handler: () => (a.last(), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.backupNow(), true), legend: 'legend.backupNow' },
    { keys: 'f7', handler: () => (a.verify(), true), legend: 'legend.verify' },
    { keys: 'f8', handler: () => (a.settings(), true), legend: 'legend.backupSettings' },
    { keys: 'f9', handler: () => (a.integrity(), true), legend: 'legend.integrityCheck' },
    { keys: 'f11', handler: () => (a.maintenance(), true), legend: 'legend.maintenance' },
    { keys: 'alt+t', handler: () => (a.testRestore(), true), legend: 'legend.testRestore' },
    { keys: 'alt+r', handler: () => (a.restore(), true), legend: 'legend.restore' },
  ];
}
