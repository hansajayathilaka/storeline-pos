<script lang="ts">
  import { untrack } from 'svelte';
  import { formatDate, parseDateInput } from '../format';
  import { t } from '../i18n';

  interface Props {
    value: string;
    businessDate: string;
    onchange: (value: string) => void;
    onenter?: () => void;
    allowFuture?: boolean;
    /** An optional date: clearing the text clears the date (`''`). */
    allowEmpty?: boolean;
    disabled?: boolean;
    label: string;
    testid?: string;
  }
  let {
    value,
    businessDate,
    onchange,
    onenter,
    allowFuture = false,
    allowEmpty = false,
    disabled = false,
    label,
    testid,
  }: Props = $props();

  let text = $state(untrack(() => formatDate(value)));
  let editing = $state(false);
  let error = $state('');
  /** Typed in since it was last read: only then can the text say something new. */
  let touched = false;
  let previous = untrack(() => value);
  let lastValue = untrack(() => value);

  $effect(() => {
    if (value !== lastValue) {
      lastValue = value;
      if (!editing) {
        text = formatDate(value);
        error = '';
        touched = false;
      }
    }
  });

  /** Tells the owner; the owner's own answer to it is not an outside change. */
  function emit(next: string): void {
    lastValue = next;
    onchange(next);
  }

  function commit(show: boolean): boolean {
    if (!touched && error === '') {
      if (show) text = formatDate(value);
      return true;
    }
    const parsed = parseDateInput(text, businessDate);
    if (!parsed.ok) {
      if (parsed.reason === 'empty' && (allowEmpty || value === '')) {
        error = '';
        previous = '';
        if (value !== '') emit('');
        return true;
      }
      // Unreadable or cleared text stays, with its message: a save stops on it (inputGuard).
      error = t(`input.dateError.${parsed.reason}`);
      return false;
    }
    if (!allowFuture && parsed.value > businessDate) {
      error = t('input.dateError.future');
      return false;
    }
    error = '';
    touched = false;
    previous = parsed.value;
    if (parsed.value !== value) emit(parsed.value);
    if (show) text = formatDate(parsed.value);
    return true;
  }

  function onkeydown(e: KeyboardEvent): void {
    // Ctrl+Enter belongs to the dialog: it accepts warnings.
    if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      if (commit(true)) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = formatDate(previous);
      error = '';
      touched = false;
      editing = false;
      if (previous !== value) emit(previous);
      (e.currentTarget as HTMLInputElement).blur();
    }
  }
</script>

<span class="wrap">
  <input
    class="input mono date"
    class:bad={error !== ''}
    data-testid={testid}
    aria-label={label}
    aria-invalid={error !== '' ? 'true' : undefined}
    data-typed={error !== '' ? 'bad' : 'ok'}
    {disabled}
    autocomplete="off"
    spellcheck="false"
    value={text}
    onfocus={() => {
      editing = true;
      // Text that could not be read stays for the user to correct.
      if (error === '') text = formatDate(value);
    }}
    oninput={(e) => {
      text = (e.currentTarget as HTMLInputElement).value;
      touched = true;
      error = '';
    }}
    onblur={() => {
      editing = false;
      commit(true);
    }}
    {onkeydown}
  />
  {#if error}<span class="err" role="alert">{error}</span>{/if}
</span>

<style>
  .wrap {
    position: relative;
    display: block;
    width: 100%;
  }
  .date {
    max-width: 130px;
  }
  .bad {
    border-color: var(--danger);
  }
  .err {
    position: absolute;
    left: 0;
    top: 100%;
    z-index: 2;
    padding: 1px 6px;
    border-radius: 3px;
    background: var(--danger-bg);
    color: var(--danger);
    font-size: calc(11px * var(--fs-scale));
    white-space: nowrap;
  }
</style>
