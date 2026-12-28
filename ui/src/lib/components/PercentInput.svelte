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
  let previous = untrack(() => value);
  let lastValue = untrack(() => value);

  $effect(() => {
    if (value !== lastValue) {
      lastValue = value;
      if (!editing) text = shown(value);
    }
  });

  function commit(show: boolean): boolean {
    const parsed = parsePct(text);
    if (!parsed.ok) {
      error = parsed.reason === 'empty' ? '' : t(`input.error.${parsed.reason}`);
      if (show) text = shown(value);
      return false;
    }
    error = '';
    previous = parsed.value;
    if (parsed.value !== value) onchange(parsed.value);
    if (show) text = formatPct(parsed.value);
    return true;
  }

  function oninput(e: Event): void {
    text = (e.currentTarget as HTMLInputElement).value;
    const parsed = parsePct(text);
    if (parsed.ok) {
      error = '';
      if (parsed.value !== value) onchange(parsed.value);
    } else if (text.trim() !== '') {
      error = t(`input.error.${parsed.reason}`);
    }
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (commit(true)) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = shown(previous);
      error = '';
      editing = false;
      if (previous !== null && previous !== value) onchange(previous);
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
    {disabled}
    inputmode="decimal"
    autocomplete="off"
    spellcheck="false"
    value={text}
    onfocus={() => {
      editing = true;
      text = value === 0 ? '' : shown(value);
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
