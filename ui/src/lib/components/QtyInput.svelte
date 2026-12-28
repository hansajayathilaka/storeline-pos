<script lang="ts">
  import { untrack } from 'svelte';
  import { formatQty, parseQty, type ParseResult } from '../format';
  import { t } from '../i18n';

  interface Props {
    value: number;
    onchange: (value: number) => void;
    onenter?: () => void;
    allowDecimals?: boolean;
    /** A signed quantity (a stock adjustment takes stock out with a minus). */
    allowNegative?: boolean;
    disabled?: boolean;
    label: string;
    testid?: string;
  }
  let {
    value,
    onchange,
    onenter,
    allowDecimals = true,
    allowNegative = false,
    disabled = false,
    label,
    testid,
  }: Props = $props();

  let text = $state(untrack(() => formatQty(value)));
  let editing = $state(false);
  let error = $state('');
  let previous = untrack(() => value);
  let lastValue = untrack(() => value);

  $effect(() => {
    if (value !== lastValue) {
      lastValue = value;
      if (!editing) text = formatQty(value);
    }
  });

  function report(parsed: Extract<ParseResult, { ok: false }>): void {
    error = parsed.reason === 'empty' ? '' : t(`input.error.${parsed.reason}`);
  }

  function commit(show: boolean): boolean {
    const parsed = parseQty(text, { allowDecimals, allowNegative });
    if (!parsed.ok) {
      report(parsed);
      if (show) text = formatQty(value);
      return false;
    }
    error = '';
    previous = parsed.value;
    if (parsed.value !== value) onchange(parsed.value);
    if (show) text = formatQty(parsed.value);
    return true;
  }

  function oninput(e: Event): void {
    text = (e.currentTarget as HTMLInputElement).value;
    const parsed = parseQty(text, { allowDecimals, allowNegative });
    if (parsed.ok) {
      error = '';
      if (parsed.value !== value) onchange(parsed.value);
    } else if (text.trim() !== '') {
      report(parsed);
    }
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (commit(true)) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = formatQty(previous);
      error = '';
      editing = false;
      if (previous !== value) onchange(previous);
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
    {disabled}
    inputmode="decimal"
    autocomplete="off"
    spellcheck="false"
    value={text}
    onfocus={() => {
      editing = true;
      text = value === 0 ? '' : formatQty(value);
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
