import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface InsuranceKeyActions {
  move: (delta: number) => void;
  open: () => void;
  newBill: () => void;
  refresh: () => void;
  addItem: () => void;
  save: () => void;
  issue: () => void;
  print: () => void;
  cancelBill: () => void;
  revise: () => void;
  customer: () => void;
  back: () => void;
}

/** Insurance bill keys (F09 §5). The list and the bill editor share these; each action checks its state. */
export function insuranceKeys(a: InsuranceKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'enter', handler: () => (a.open(), true), legend: 'legend.open' },
    { keys: 'f3', handler: () => (a.newBill(), true), legend: 'legend.addOrNew' },
    { keys: 'f4', handler: () => (a.save(), true), legend: 'legend.save' },
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.issue(), true), legend: 'legend.issue' },
    { keys: 'f7', handler: () => (a.cancelBill(), true), legend: 'legend.cancelBill' },
    { keys: 'f8', handler: () => (a.print(), true), legend: 'legend.print' },
    { keys: 'alt+v', handler: () => (a.revise(), true), legend: 'legend.revise' },
    { keys: 'ctrl+u', handler: () => (a.customer(), true), legend: 'legend.customerSearch' },
    { keys: 'escape', handler: () => (a.back(), true), legend: 'legend.backToScreen' },
  ];
}
