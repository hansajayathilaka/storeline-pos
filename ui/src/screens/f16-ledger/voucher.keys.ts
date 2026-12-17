import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface VoucherKeyActions {
  moveRegister: (delta: number) => void;
  newVoucher: () => void;
  addLine: () => void;
  removeLine: () => void;
  post: () => void;
  reverse: () => void;
  print: () => void;
}

/**
 * Keys of the manual voucher and journal screens (F16-FR-020..023). F6 clears the form, F3 adds a
 * line and F4 removes the selected one, F7 posts, F8 reverses the selected posted item (with a
 * reason) and F9 previews it for print. Alt+↑↓ moves through the register below the form. Every
 * handler checks the user's rights again before it acts.
 */
export function voucherKeys(a: VoucherKeyActions): BindingSpec[] {
  return [
    {
      keys: 'alt+arrowdown',
      handler: () => a.moveRegister(1),
      legend: 'legend.move',
      display: 'Alt+↑↓',
    },
    { keys: 'alt+arrowup', handler: () => a.moveRegister(-1) },
    { keys: 'f6', handler: a.newVoucher, legend: 'legend.new' },
    { keys: 'f3', handler: a.addLine, legend: 'voucher.legend.addLine' },
    { keys: 'f4', handler: a.removeLine, legend: 'voucher.legend.removeLine' },
    { keys: 'f7', handler: a.post, legend: 'legend.post' },
    { keys: 'f8', handler: a.reverse, legend: 'voucher.legend.reverse' },
    { keys: 'f9', handler: a.print, legend: 'legend.print' },
  ];
}
