import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ItemCardKeyActions {
  save: () => void;
  print: () => void;
  refresh: () => void;
}

/** Item card keys (plan §5, S17). */
export function itemCardKeys(a: ItemCardKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.save, legend: 'legend.save' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'alt+r', handler: a.refresh, legend: 'legend.refresh' },
  ];
}
