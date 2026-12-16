import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface PeriodKeyActions {
  movePeriod: (delta: number) => void;
  moveYear: (delta: number) => void;
  run: () => void;
  newYear: () => void;
  closePeriod: () => void;
  reopenPeriod: () => void;
  yearClose: () => void;
}

/**
 * Keys of the periods and year-end screen (F16-FR-040..042). F9 is the calculator, so the
 * year-end close is on F10. The screen only offers the keys the user's permissions allow;
 * the handlers check again before they act.
 */
export function periodKeys(a: PeriodKeyActions): BindingSpec[] {
  return [
    {
      keys: 'arrowdown',
      handler: () => (a.movePeriod(1), true),
      legend: 'legend.move',
      display: '↑↓',
    },
    { keys: 'arrowup', handler: () => (a.movePeriod(-1), true) },
    {
      keys: 'arrowright',
      handler: () => (a.moveYear(1), true),
      legend: 'ledger.periods.legend.year',
      display: '←→',
    },
    { keys: 'arrowleft', handler: () => (a.moveYear(-1), true) },
    { keys: 'f5', handler: () => (a.run(), true), legend: 'legend.refresh' },
    { keys: 'f6', handler: () => (a.newYear(), true), legend: 'ledger.periods.legend.newYear' },
    { keys: 'f7', handler: () => (a.closePeriod(), true), legend: 'ledger.periods.legend.close' },
    { keys: 'f8', handler: () => (a.reopenPeriod(), true), legend: 'ledger.periods.legend.reopen' },
    {
      keys: 'f10',
      handler: () => (a.yearClose(), true),
      legend: 'ledger.periods.legend.yearClose',
    },
  ];
}
