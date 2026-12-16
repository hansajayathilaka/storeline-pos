import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface RecKeyActions {
  move: (delta: number) => void;
  toggle: () => void;
  adjust: () => void;
  finish: () => void;
  cancel: () => void;
  refresh: () => void;
  back: () => void;
  start: () => void;
  open: () => void;
}

/** Keys of the setup and list view: start a reconciliation, open a saved one. */
export function recSetupKeys(a: RecKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'f2', handler: () => (a.start(), true), legend: 'ledger.legend.start' },
    { keys: 'enter', handler: () => (a.open(), true), legend: 'ledger.legend.open' },
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
  ];
}

/** Keys of an open reconciliation (F16-FR-032): tick lines, add charges, finish or cancel a draft. */
export function recDetailKeys(a: RecKeyActions, draft: boolean): BindingSpec[] {
  const common: BindingSpec[] = [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'escape', handler: () => (a.back(), true), legend: 'ledger.legend.back' },
  ];
  if (!draft) return common;
  return [
    ...common,
    { keys: 'space', handler: () => (a.toggle(), true), legend: 'ledger.legend.tick' },
    { keys: 'f5', handler: () => (a.refresh(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.adjust(), true), legend: 'ledger.legend.adjust' },
    { keys: 'f7', handler: () => (a.finish(), true), legend: 'ledger.legend.finish' },
    { keys: 'alt+x', handler: () => (a.cancel(), true), legend: 'ledger.legend.cancel' },
  ];
}
