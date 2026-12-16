import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface BookKeyActions {
  move: (delta: number) => void;
  run: () => void;
  report: () => void;
  focusAccount: () => void;
}

/** Cash book and bank book keys (F16-FR-030). */
export function bookKeys(a: BookKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'f9', handler: () => (a.report(), true), legend: 'ledger.legend.report' },
    { keys: 'alt+a', handler: () => (a.focusAccount(), true), legend: 'ledger.legend.account' },
  ];
}
