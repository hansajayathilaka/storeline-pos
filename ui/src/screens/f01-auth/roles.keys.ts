import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface RolesKeyActions {
  move: (dRow: number, dCol: number) => void;
  toggle: () => void;
  save: () => void;
  reload: () => void;
  create: () => void;
}

export function rolesKeys(a: RolesKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1, 0), legend: 'legend.move', display: '↑↓←→' },
    { keys: 'arrowup', handler: () => a.move(-1, 0) },
    { keys: 'arrowright', handler: () => a.move(0, 1) },
    { keys: 'arrowleft', handler: () => a.move(0, -1) },
    { keys: 'space', handler: a.toggle, legend: 'legend.toggle' },
    { keys: 'enter', handler: a.toggle, legend: 'legend.toggle' },
    { keys: 'f5', handler: a.save, legend: 'legend.save' },
    { keys: 'insert', handler: a.create, legend: 'legend.new' },
    { keys: 'alt+r', handler: a.reload, legend: 'legend.refresh' },
  ];
}
