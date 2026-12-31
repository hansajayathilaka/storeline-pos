import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface SupplierCardKeyActions {
  refresh: () => void;
  edit: () => void;
  pay: () => void;
  bill: () => void;
  note: () => void;
  taxStatus: () => void;
  print: () => void;
}

/** Supplier card keys (plan §5, S22). */
export function supplierCardKeys(a: SupplierCardKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'alt+p', handler: a.pay, legend: 'legend.pay' },
    { keys: 'alt+b', handler: a.bill, legend: 'legend.bill' },
    { keys: 'alt+e', handler: a.edit, legend: 'legend.edit' },
    { keys: 'alt+n', handler: a.note, legend: 'legend.note' },
    { keys: 'alt+t', handler: a.taxStatus, legend: 'legend.taxStatus' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
  ];
}
