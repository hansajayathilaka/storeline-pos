import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface SupplierCardKeyActions {
  refresh: () => void;
  print: () => void;
}

/** Supplier card keys (plan §5, S22). */
export function supplierCardKeys(a: SupplierCardKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
  ];
}
