import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface AuditKeyActions {
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  run: () => void;
  next: () => void;
  prev: () => void;
  focusFilters: () => void;
}

/** Audit log keys (plan §5, S44). */
export function auditKeys(a: AuditKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => (a.move(1), true), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => (a.move(-1), true) },
    { keys: 'home', handler: () => (a.first(), true) },
    { keys: 'end', handler: () => (a.last(), true) },
    { keys: 'pagedown', handler: () => (a.next(), true), legend: 'legend.nextPage' },
    { keys: 'pageup', handler: () => (a.prev(), true), legend: 'legend.prevPage' },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.run' },
    { keys: 'alt+f', handler: () => (a.focusFilters(), true), legend: 'legend.filters' },
  ];
}
