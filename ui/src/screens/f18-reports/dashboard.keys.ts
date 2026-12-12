import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface DashboardKeyActions {
  move: (dx: number, dy: number) => void;
  open: () => void;
  first: () => void;
  last: () => void;
  refresh: () => void;
}

/** Screen-scope keys of the dashboard; they appear in the status-bar legend. */
export function dashboardKeys(a: DashboardKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowright', handler: () => a.move(1, 0), legend: 'legend.moveTile', display: '←↑↓→' },
    { keys: 'arrowleft', handler: () => a.move(-1, 0) },
    { keys: 'arrowdown', handler: () => a.move(0, 1) },
    { keys: 'arrowup', handler: () => a.move(0, -1) },
    { keys: 'home', handler: a.first },
    { keys: 'end', handler: a.last },
    { keys: 'enter', handler: a.open, legend: 'legend.openTile' },
    { keys: 'f5', handler: a.refresh, legend: 'legend.refresh' },
  ];
}
