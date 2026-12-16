import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ChequeKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  run: () => void;
  mark: () => void;
  deposit: () => void;
  clear: () => void;
  returnCheque: () => void;
  redeposit: () => void;
  closeOrCancel: () => void;
}

/** Cheque register keys (plan §5, S42). Actions apply to the highlighted cheque, or the marked ones for a deposit. */
export function chequeKeys(a: ChequeKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'home', handler: () => (a.first(), true) },
    { keys: 'end', handler: () => (a.last(), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'space', handler: () => (a.mark(), true), legend: 'legend.markCheque' },
    { keys: 'f6', handler: () => (a.deposit(), true), legend: 'legend.deposit' },
    { keys: 'f7', handler: () => (a.clear(), true), legend: 'legend.clearCheque' },
    { keys: 'f8', handler: () => (a.returnCheque(), true), legend: 'legend.returnCheque' },
    { keys: 'alt+e', handler: () => (a.redeposit(), true), legend: 'legend.redeposit' },
    { keys: 'alt+x', handler: () => (a.closeOrCancel(), true), legend: 'legend.closeCheque' },
  ];
}
