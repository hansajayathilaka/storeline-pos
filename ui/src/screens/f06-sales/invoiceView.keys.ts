import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface InvoiceViewKeyActions {
  reprint: () => void;
  voidInvoice: () => void;
  salesReturn: () => void;
  refresh: () => void;
}

/** Posted-invoice view keys (plan §5, S13). */
export function invoiceViewKeys(a: InvoiceViewKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.reprint, legend: 'legend.reprint' },
    { keys: 'alt+v', handler: a.voidInvoice, legend: 'legend.void' },
    { keys: 'alt+r', handler: a.salesReturn, legend: 'legend.return' },
  ];
}
