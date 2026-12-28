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
    disabled = false,
    label,
    testid,
  }: Props = $props();

  let text = $state(untrack(() => formatDate(value)));
  let editing = $state(false);
  let error = $state('');
  let previous = untrack(() => value);
  let lastValue = untrack(() => value);

  $effect(() => {
    if (value !== lastValue) {
      lastValue = value;
      if (!editing) text = formatDate(value);
    }
  });

  function commit(show: boolean): boolean {
    const parsed = parseDateInput(text, businessDate);
    if (!parsed.ok) {
      error = parsed.reason === 'empty' ? '' : t(`input.dateError.${parsed.reason}`);
      if (show) text = formatDate(value);
      return false;
    }
    if (!allowFuture && parsed.value > businessDate) {
      error = t('input.dateError.future');
      if (show) text = formatDate(value);
      return false;
    }
    error = '';
    previous = parsed.value;
    if (parsed.value !== value) onchange(parsed.value);
    if (show) text = formatDate(parsed.value);
    return true;
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (commit(true)) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = formatDate(previous);
      error = '';
      editing = false;
      if (previous !== value) onchange(previous);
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
    {disabled}
    autocomplete="off"
    spellcheck="false"
    value={text}
    onfocus={() => {
      editing = true;
      text = formatDate(value);
    }}
    oninput={(e) => {
      text = (e.currentTarget as HTMLInputElement).value;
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
