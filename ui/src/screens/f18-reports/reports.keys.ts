import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ReportsIndexKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
}

export function reportsIndexKeys(a: ReportsIndexKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
  ];
}
