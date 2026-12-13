import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface CashUpKeyActions {
  post: () => void;
  refresh: () => void;
}

/** Cash-up keys (plan §5, S15). */
export function cashUpKeys(a: CashUpKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.post, legend: 'legend.post' },
    { keys: 'alt+r', handler: a.refresh, legend: 'legend.refresh' },
  ];
}
