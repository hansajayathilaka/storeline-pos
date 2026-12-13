import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ReportViewerKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  run: () => void;
  print: () => void;
  exportCsv: () => void;
  focusFilters: () => void;
}

export function reportViewerKeys(a: ReportViewerKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.move(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.move(-1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.open' },
    { keys: 'f5', handler: a.run, legend: 'legend.runReport' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'alt+e', handler: a.exportCsv, legend: 'legend.export' },
    { keys: 'alt+f', handler: a.focusFilters, legend: 'legend.filters' },
  ];
}
