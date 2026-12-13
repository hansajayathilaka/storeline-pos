import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ItemListKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  create: () => void;
  refresh: () => void;
  print: () => void;
  filters: () => void;
}

/** Item list keys (plan §5, S16). */
export function itemListKeys(a: ItemListKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
    { keys: 'insert', handler: a.create, legend: 'legend.newItem' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'alt+f', handler: a.filters, legend: 'legend.filters' },
  ];
}
