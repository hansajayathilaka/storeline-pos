import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface InvoiceKeyActions {
  item: () => void;
  customer: () => void;
  pay: () => void;
  park: () => void;
  reprint: () => void;
  mechanic: () => void;
  salesperson: () => void;
  vehicle: () => void;
  discount: () => void;
  notes: () => void;
  acknowledge: () => void;
}

/** Invoice screen keys (plan §5). Enter/arrows/Ins/Ctrl+Del live in the grid scope. */
export function invoiceKeys(a: InvoiceKeyActions): BindingSpec[] {
  return [
    { keys: 'f3', handler: a.item, legend: 'legend.itemSearch' },
    { keys: 'f4', handler: a.customer, legend: 'legend.customerSearch' },
    { keys: 'f5', handler: a.pay, legend: 'legend.pay' },
    { keys: 'f6', handler: a.park, legend: 'legend.park' },
    { keys: 'f8', handler: a.reprint, legend: 'legend.reprint' },
    { keys: 'alt+m', handler: a.mechanic, legend: 'legend.mechanic' },
    { keys: 'alt+e', handler: a.salesperson, legend: 'legend.salesperson' },
    { keys: 'alt+v', handler: a.vehicle, legend: 'legend.vehicle' },
    { keys: 'alt+d', handler: a.discount, legend: 'legend.invoiceDiscount' },
    { keys: 'alt+n', handler: a.notes, legend: 'legend.notes' },
    { keys: 'ctrl+enter', handler: a.acknowledge, legend: 'legend.acknowledge' },
  ];
}
