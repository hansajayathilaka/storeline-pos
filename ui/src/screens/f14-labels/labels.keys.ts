import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface LabelKeyActions {
  refresh: () => void;
  print: () => void;
}

/** Label job keys (plan §5, S46). */
export function labelKeys(a: LabelKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
    { keys: 'f8', handler: () => (a.print(), true), legend: 'legend.printLabels' },
  ];
}
