import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface DaySummaryKeyActions {
  run: () => void;
  cashUp: () => void;
}

/** Daily summary keys (plan §5, S14). */
export function daySummaryKeys(a: DaySummaryKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.run, legend: 'legend.run' },
    { keys: 'alt+u', handler: a.cashUp, legend: 'legend.cashUp' },
  ];
}
