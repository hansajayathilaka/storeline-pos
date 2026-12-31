<script lang="ts">
  import { untrack } from 'svelte';
  import { formatPct, parsePct } from '../format';
  import { t } from '../i18n';

  interface Props {
    /** `null` when the value is hidden (a cost the user may not see, SEC-009): shown blank. */
    value: number | null;
    onchange: (value: number) => void;
    onenter?: () => void;
    disabled?: boolean;
    label: string;
    testid?: string;
  }
  let { value, onchange, onenter, disabled = false, label, testid }: Props = $props();

  const shown = (v: number | null): string => (v === null ? '' : formatPct(v));

  let text = $state(untrack(() => shown(value)));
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
        text = shown(value);
        error = '';
        touched = false;
      }
    }
  });

  /** Tells the owner; the owner's own answer to it is not an outside change. */
  function emit(next: number): void {
    lastValue = next;
    onchange(next);
  }

  function commit(show: boolean): boolean {
    if (!touched && error === '') {
      if (show) text = shown(value);
      return true;
    }
    const parsed = parsePct(text);
    if (!parsed.ok) {
      // Unreadable or cleared text stays, with its message: a save stops on it (inputGuard).
      if (parsed.reason === 'empty' && (value === 0 || value === null)) {
        error = '';
        if (show) text = shown(value);
        return true;
      }
      error = t(`input.error.${parsed.reason}`);
      return false;
    }
    error = '';
    touched = false;
    previous = parsed.value;
    if (parsed.value !== value) emit(parsed.value);
    if (show) text = formatPct(parsed.value);
    return true;
  }

  function oninput(e: Event): void {
    text = (e.currentTarget as HTMLInputElement).value;
    touched = true;
    const parsed = parsePct(text);
    if (parsed.ok) {
      error = '';
      if (parsed.value !== value) emit(parsed.value);
    } else if (text.trim() !== '') {
      error = t(`input.error.${parsed.reason}`);
    }
  }

  function onkeydown(e: KeyboardEvent): void {
    // Ctrl+Enter belongs to the dialog: it accepts warnings.
    if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      if (commit(true)) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = shown(previous);
      error = '';
      touched = false;
      editing = false;
      if (previous !== null && previous !== value) emit(previous);
      (e.currentTarget as HTMLInputElement).blur();
    }
  }
</script>

<span class="wrap">
  <input
    class="input num"
    class:bad={error !== ''}
    data-testid={testid}
    aria-label={label}
    aria-invalid={error !== '' ? 'true' : undefined}
    data-typed={error !== '' ? 'bad' : 'ok'}
    {disabled}
    inputmode="decimal"
    autocomplete="off"
    spellcheck="false"
    value={text}
    onfocus={() => {
      editing = true;
      // Text that could not be read stays for the user to correct.
      if (error === '') text = value === 0 ? '' : shown(value);
    }}
    {oninput}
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
