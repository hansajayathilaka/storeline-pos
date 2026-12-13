import type { BindingSpec } from '../../lib/keyboard/manager.svelte';
import type { MechanicMode } from './mechanics.state.svelte';

export interface MechanicKeyActions {
  mode: () => MechanicMode;
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  back: () => void;
  run: () => void;
}

/** Mechanic list and card keys (plan §5, S43). */
export function mechanicKeys(a: MechanicKeyActions): BindingSpec[] {
  return [
    {
      keys: 'arrowdown',
      handler: () => (a.mode() === 'list' ? (a.move(1), true) : false),
      legend: 'legend.move',
      display: '↑↓',
    },
    { keys: 'arrowup', handler: () => (a.mode() === 'list' ? (a.move(-1), true) : false) },
    { keys: 'home', handler: () => (a.mode() === 'list' ? (a.first(), true) : false) },
    { keys: 'end', handler: () => (a.mode() === 'list' ? (a.last(), true) : false) },
    {
      keys: 'enter',
      handler: () => (a.mode() === 'list' ? (a.open(), true) : false),
      legend: 'legend.open',
      allowInInput: true,
    },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    {
      keys: 'escape',
      handler: () => {
        if (a.mode() === 'list') return false;
        a.back();
        return true;
      },
      legend: 'legend.back',
      allowInInput: true,
    },
  ];
}
