import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface LabelKeyActions {
  refresh: () => void;
  print: () => void;
  decode: () => void;
  templates: () => void;
}

/** Label keys (plan §5, S46): F5 refresh, F8 print, F6 decode (Owner or Manager), F7 template editor. */
export function labelKeys(a: LabelKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
    { keys: 'f8', handler: () => (a.print(), true), legend: 'legend.printLabels' },
    { keys: 'f6', handler: () => (a.decode(), true), legend: 'labels.decodeKey' },
    { keys: 'f7', handler: () => (a.templates(), true), legend: 'labels.templatesKey' },
  ];
}
