import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface MastersKeyActions {
  choose: () => void;
  check: () => void;
  importNow: () => void;
}

/** Master import keys. F5 is save/post (ui-guidelines §2): here, the import. */
export function mastersKeys(a: MastersKeyActions): BindingSpec[] {
  /** A held key must not run the next step by itself. */
  const once = (run: () => void) => (e: KeyboardEvent) => {
    if (!e.repeat) run();
  };
  return [
    { keys: 'alt+o', handler: once(a.choose), legend: 'masters.keys.choose' },
    { keys: 'alt+c', handler: once(a.check), legend: 'masters.keys.check' },
    { keys: 'f5', handler: once(a.importNow), legend: 'masters.keys.import', allowInInput: true },
  ];
}
