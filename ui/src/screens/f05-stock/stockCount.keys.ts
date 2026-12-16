import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface StockCountKeyActions {
  addItem: () => void;
  save: () => void;
  refresh: () => void;
  variance: () => void;
  cancel: () => void;
  post: () => void;
}

/** Stock count keys (F05-FR-020..026). Quantities are typed in the grid; F-keys act on the whole count. */
export function stockCountKeys(a: StockCountKeyActions): BindingSpec[] {
  return [
    { keys: 'f3', handler: () => (a.addItem(), true), legend: 'legend.addItem' },
    { keys: 'f4', handler: () => (a.save(), true), legend: 'legend.saveCounts' },
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.variance(), true), legend: 'legend.variance' },
    { keys: 'f7', handler: () => (a.cancel(), true), legend: 'legend.cancelCount' },
    { keys: 'f8', handler: () => (a.post(), true), legend: 'legend.postCount' },
  ];
}
