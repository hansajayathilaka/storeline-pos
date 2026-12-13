import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface GrnKeyActions {
  item: () => void;
  supplier: () => void;
  extraCosts: () => void;
  post: () => void;
  park: () => void;
  print: () => void;
  acknowledge: () => void;
}

/** GRN entry keys (plan §5, S24). */
export function grnKeys(a: GrnKeyActions): BindingSpec[] {
  return [
    { keys: 'f3', handler: a.item, legend: 'legend.itemSearch' },
    { keys: 'f4', handler: a.supplier, legend: 'legend.supplierSearch' },
    { keys: 'alt+x', handler: a.extraCosts, legend: 'legend.extraCosts' },
    { keys: 'f5', handler: a.post, legend: 'legend.post' },
    { keys: 'f6', handler: a.park, legend: 'legend.park' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'ctrl+enter', handler: a.acknowledge, legend: 'legend.acknowledge' },
  ];
}
