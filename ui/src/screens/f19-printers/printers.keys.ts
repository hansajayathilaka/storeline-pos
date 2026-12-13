import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface PrinterKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  run: () => void;
  preview: () => void;
}

/** Printer and template keys (plan §5, S47). */
export function printerKeys(a: PrinterKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'home', handler: () => (a.first(), true) },
    { keys: 'end', handler: () => (a.last(), true) },
    {
      keys: 'enter',
      handler: () => (a.preview(), true),
      legend: 'legend.preview',
      allowInInput: true,
    },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
  ];
}
