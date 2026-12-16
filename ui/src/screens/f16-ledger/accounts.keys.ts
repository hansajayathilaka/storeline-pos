import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface AccountKeyActions {
  move: (delta: number) => void;
  newBank: () => void;
  newCash: () => void;
  edit: () => void;
  run: () => void;
}

/** Bank and cash account keys (F16-FR-003). Writes are Owner-only; the screen hides the keys it cannot use. */
export function accountKeys(a: AccountKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.newBank(), true), legend: 'ledger.legend.newBank' },
    { keys: 'f7', handler: () => (a.newCash(), true), legend: 'ledger.legend.newCash' },
    { keys: 'enter', handler: () => (a.edit(), true), legend: 'ledger.legend.edit' },
  ];
}
