import type { BindingSpec } from '../../lib/keyboard/manager.svelte';
import type { MechanicForm, MechanicMode } from './mechanics.state.svelte';

export interface MechanicKeyActions {
  mode: () => MechanicMode;
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  back: () => void;
  run: () => void;
  create: () => void;
  edit: () => void;
  schemes: () => void;
  formOpen: () => boolean;
  closeForm: () => void;
  openForm: (form: Exclude<MechanicForm, 'none'>) => void;
}

/** Mechanic list and card keys (plan §5, S43). */
export function mechanicKeys(a: MechanicKeyActions): BindingSpec[] {
  const onCard = (fn: () => void) => () => {
    if (a.mode() !== 'card') return false;
    fn();
    return true;
  };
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
      keys: 'insert',
      handler: () => (a.mode() === 'list' ? (a.create(), true) : false),
      legend: 'legend.new',
    },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'alt+e', handler: onCard(a.edit), legend: 'legend.edit' },
    {
      keys: 'alt+c',
      handler: () => (a.mode() === 'list' ? (a.schemes(), true) : false),
      legend: 'mech.schemes',
    },
    { keys: 'alt+t', handler: onCard(() => a.openForm('settle')), legend: 'mech.key.settle' },
    { keys: 'alt+p', handler: onCard(() => a.openForm('pay')), legend: 'mech.key.pay' },
    { keys: 'alt+v', handler: onCard(() => a.openForm('reverse')), legend: 'mech.key.reverse' },
    {
      keys: 'escape',
      handler: () => {
        if (a.mode() === 'list') return false;
        // An open action form closes first; the card is left on the next Escape.
        if (a.formOpen()) {
          a.closeForm();
          return true;
        }
        a.back();
        return true;
      },
      legend: 'legend.back',
      allowInInput: true,
    },
  ];
}
