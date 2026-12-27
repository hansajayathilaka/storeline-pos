import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface RefKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  edit: () => void;
  add: () => void;
  refresh: () => void;
  toggle: () => void;
  remove: () => void;
  merge: () => void;
  search: () => void;
  /** Two-pane screens only. */
  pane?: (side: 'left' | 'right') => void;
}

/** A focused button or checkbox keeps its own Enter. */
function onControl(e: KeyboardEvent): boolean {
  return e.target instanceof HTMLButtonElement || e.target instanceof HTMLInputElement;
}

/** Maintenance screen keys (F03 §6). */
export function refKeys(a: RefKeyActions): BindingSpec[] {
  // A focused list selector keeps its own arrows, Home and End.
  const nav = (run: () => void) => (e: KeyboardEvent) =>
    e.target instanceof HTMLSelectElement ? false : run();
  const specs: BindingSpec[] = [
    { keys: 'arrowdown', handler: nav(() => a.move(1)), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: nav(() => a.move(-1)) },
    { keys: 'home', handler: nav(() => a.first()) },
    { keys: 'end', handler: nav(() => a.last()) },
    {
      keys: 'enter',
      handler: (e) => (onControl(e) ? false : a.edit()),
      legend: 'legend.edit',
    },
    { keys: 'insert', handler: () => a.add(), legend: 'legend.new' },
    { keys: 'f5', handler: () => a.refresh(), legend: 'legend.refresh' },
    { keys: 'f7', handler: () => a.toggle(), legend: 'legend.activate' },
    { keys: 'ctrl+delete', handler: () => a.remove(), legend: 'legend.delete' },
    { keys: 'ctrl+m', handler: () => a.merge(), legend: 'legend.merge' },
    { keys: 'alt+f', handler: () => a.search(), legend: 'legend.filters' },
  ];
  const pane = a.pane;
  if (pane) {
    specs.push(
      { keys: 'arrowleft', handler: () => pane('left'), legend: 'legend.pane', display: '←→' },
      { keys: 'arrowright', handler: () => pane('right') },
    );
  }
  return specs;
}
