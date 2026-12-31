import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface ItemCardKeyActions {
  save: () => void;
  print: () => void;
  refresh: () => void;
  /** Set while the Barcodes tab is open and the user may edit the item. */
  barcode?: () => void;
}

/** Item card keys (plan §5, S17). */
export function itemCardKeys(a: ItemCardKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.save, legend: 'legend.save' },
    { keys: 'f8', handler: a.print, legend: 'legend.print' },
    { keys: 'alt+r', handler: a.refresh, legend: 'legend.refresh' },
    ...(a.barcode ? [{ keys: 'alt+g', handler: a.barcode, legend: 'legend.generateBarcode' }] : []),
  ];
}
