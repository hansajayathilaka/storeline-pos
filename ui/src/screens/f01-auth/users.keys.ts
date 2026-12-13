import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface UsersKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  create: () => void;
  refresh: () => void;
}

export function usersKeys(a: UsersKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.edit' },
    { keys: 'insert', handler: a.create, legend: 'legend.newUser' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
  ];
}
