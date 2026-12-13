import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface NumberSeriesKeyActions {
  save: () => void;
  reload: () => void;
}

export function numberSeriesKeys(a: NumberSeriesKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.save, legend: 'legend.save' },
    { keys: 'alt+r', handler: a.reload, legend: 'legend.refresh' },
  ];
}
