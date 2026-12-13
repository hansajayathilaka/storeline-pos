import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface StockHistoryKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  openSource: () => void;
  refresh: () => void;
  print: () => void;
  filters: () => void;
}

/** Stock history keys (plan §5, S21). */
export function stockHistoryKeys(a: StockHistoryKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.openSource, legend: 'legend.openSource' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.run' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'alt+f', handler: a.filters, legend: 'legend.filters' },
  ];
}
