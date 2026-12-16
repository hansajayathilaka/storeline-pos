import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface AdjustmentKeyActions {
  addItem: () => void;
  save: () => void;
  post: () => void;
}

/** Stock adjustment keys (F05-FR-030/031). */
export function adjustmentKeys(a: AdjustmentKeyActions): BindingSpec[] {
  return [
    { keys: 'f3', handler: () => (a.addItem(), true), legend: 'legend.addItem' },
    { keys: 'f4', handler: () => (a.save(), true), legend: 'legend.save' },
    { keys: 'f8', handler: () => (a.post(), true), legend: 'legend.post' },
  ];
}
