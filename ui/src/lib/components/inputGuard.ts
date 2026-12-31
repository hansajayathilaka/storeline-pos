// Typed text that cannot be read must never be replaced by the last readable value and then posted.
// The typed inputs (money, quantity, percent, discount, date) keep such text, show why at the field and
// mark themselves `data-typed="bad"`; every save or post asks here first and stops on a marked field.
import { flushSync } from 'svelte';

function topDialog(): Element | null {
  const open = document.querySelectorAll('[role="dialog"]');
  return open[open.length - 1] ?? null;
}

/**
 * Takes in what was typed in the focused field and checks every typed field of the open dialog (or of
 * the screen when no dialog is open). False means a field cannot be read: it has the focus and shows
 * its message, and nothing may be sent. Synchronous, so a second key press cannot slip in between.
 */
export function inputsReady(root: ParentNode = topDialog() ?? document): boolean {
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.matches('[data-typed]')) {
    // A date and a discount are read when the field is left.
    active.blur();
    flushSync();
    if (active.isConnected) active.focus();
  } else {
    flushSync();
  }
  const fields = root.querySelectorAll<HTMLInputElement>('input:not(:disabled)');
  for (const field of fields) {
    if (field.dataset.typed === 'bad') {
      field.focus();
      return false;
    }
    // A plain number or date box hands over an empty value for text it cannot read.
    if (field.validity?.badInput) {
      field.focus();
      field.reportValidity();
      return false;
    }
  }
  return true;
}
