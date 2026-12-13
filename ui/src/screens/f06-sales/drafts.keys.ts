import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface DraftsKeyActions {
  move: (delta: number) => void;
  open: () => void;
  refresh: () => void;
  first: () => void;
  last: () => void;
}

export function draftsKeys(a: DraftsKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.resume' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
  ];
}
