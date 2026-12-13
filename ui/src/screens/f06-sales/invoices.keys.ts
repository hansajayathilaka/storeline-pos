import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface InvoiceListKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  reprint: () => void;
  run: () => void;
  focusFilters: () => void;
}

/** Invoice list keys (plan §5, S12). The filter text fields keep their own keys. */
export function invoiceListKeys(a: InvoiceListKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
    { keys: 'f5', handler: a.run, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.reprint, legend: 'legend.reprint' },
    { keys: 'alt+f', handler: a.focusFilters, legend: 'legend.filters' },
  ];
}
