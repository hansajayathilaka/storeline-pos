import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface GrnListKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  create: () => void;
  refresh: () => void;
  print: () => void;
}

/** GRN list keys (plan §5, S23). */
export function grnListKeys(a: GrnListKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
    { keys: 'insert', handler: a.create, legend: 'legend.newGrn' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
  ];
}
