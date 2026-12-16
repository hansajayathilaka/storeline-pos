import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface CustomerCardKeyActions {
  refresh: () => void;
  receipt: () => void;
  note: () => void;
  edit: () => void;
}

/** Customer card keys (plan §5, S19). */
export function customerCardKeys(a: CustomerCardKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'alt+r', handler: a.receipt, legend: 'legend.receipt' },
    { keys: 'alt+n', handler: a.note, legend: 'legend.note' },
    { keys: 'alt+e', handler: a.edit, legend: 'legend.edit' },
  ];
}
