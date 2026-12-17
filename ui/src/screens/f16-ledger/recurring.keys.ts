import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface RecurringKeyActions {
  moveTemplate: (delta: number) => void;
  moveDue: (delta: number) => void;
  newTemplate: () => void;
  editTemplate: () => void;
  generate: () => void;
  post: () => void;
  skip: () => void;
  print: () => void;
}

/**
 * Keys of the recurring vouchers screen (F16-FR-024). F5 generates the due drafts, F6 adds a
 * template, F4 edits the selected one, F7 posts the selected draft, F8 skips it (with a reason) and
 * F9 previews the voucher of a posted month (F19 print).
 * The handlers check the user's rights again before they act.
 */
export function recurringKeys(a: RecurringKeyActions): BindingSpec[] {
  return [
    { keys: 'arrowdown', handler: () => a.moveDue(1), legend: 'legend.move', display: '↑↓' },
    { keys: 'arrowup', handler: () => a.moveDue(-1) },
    { keys: 'alt+arrowdown', handler: () => a.moveTemplate(1) },
    { keys: 'alt+arrowup', handler: () => a.moveTemplate(-1) },
    { keys: 'f5', handler: a.generate, legend: 'legend.runReport' },
    { keys: 'f6', handler: a.newTemplate, legend: 'legend.new' },
    { keys: 'f4', handler: a.editTemplate, legend: 'legend.edit' },
    { keys: 'f7', handler: a.post, legend: 'legend.post' },
    { keys: 'f8', handler: a.skip, legend: 'legend.skip' },
    { keys: 'f9', handler: a.print, legend: 'legend.print' },
  ];
}
