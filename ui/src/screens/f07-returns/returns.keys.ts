import type { BindingSpec } from '../../lib/keyboard/manager.svelte';
import type { ReturnMode } from './returns.state.svelte';

export interface ReturnKeyActions {
  mode: () => ReturnMode;
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  newReturn: () => void;
  run: () => void;
  post: () => void;
  back: () => void;
}

/** Sales return list and entry keys (plan §5, S41). */
export function returnKeys(a: ReturnKeyActions): BindingSpec[] {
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
    {
      keys: 'f2',
      handler: () => (a.mode() === 'list' ? (a.newReturn(), true) : false),
      legend: 'legend.newReturn',
    },
    {
      keys: 'f5',
      handler: () => {
        if (a.mode() === 'edit') {
          a.post();
          return true;
        }
        a.run();
        return true;
      },
      legend: 'legend.post',
    },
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
