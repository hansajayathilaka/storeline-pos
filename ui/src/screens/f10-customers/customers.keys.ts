import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface CustomerListKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  create: () => void;
  writeOff: () => void;
  refresh: () => void;
  print: () => void;
}

/** Customer list keys (plan §5, S18). */
export function customerListKeys(a: CustomerListKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
    { keys: 'insert', handler: a.create, legend: 'legend.newCustomer' },
    { keys: 'alt+w', handler: a.writeOff, legend: 'legend.writeOff' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
  ];
}
