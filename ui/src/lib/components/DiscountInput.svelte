<script lang="ts">
  import { untrack } from 'svelte';
  import { formatAmount, formatPct, parseMoney, parsePct } from '../format';
  import { t } from '../i18n';

  interface Props {
    bp: number;
    amount: number;
    onchange: (bp: number, amount: number) => void;
    onenter?: () => void;
    disabled?: boolean;
    label: string;
    testid?: string;
  }
  let { bp, amount, onchange, onenter, disabled = false, label, testid }: Props = $props();

  // A percent also has an amount, worked out from it. The percent is what was typed: showing the
  // amount would turn the discount into a fixed amount on the next blur.
  const display = (): string => (bp > 0 ? formatPct(bp) : amount > 0 ? formatAmount(amount) : '');
  let text = $state(untrack(() => display()));
  let editing = $state(false);
  let mode = $state<'amount' | 'pct' | null>(null);
  let error = $state('');
  let previous = untrack(() => ({ bp, amount }));
  let lastBp = untrack(() => bp);
  let lastAmount = untrack(() => amount);

  $effect(() => {
    if (bp !== lastBp || amount !== lastAmount) {
      lastBp = bp;
      lastAmount = amount;
      if (!editing) {
        text = display();
        error = '';
      }
    }
  });

  function parse(raw: string): { bp: number; amount: number } | null {
    const s = raw.trim();
    if (s === '') return { bp: 0, amount: 0 };
    if (s.endsWith('%')) {
      const r = parsePct(s);
      return r.ok ? { bp: r.value, amount: 0 } : null;
    }
    const r = parseMoney(s);
    return r.ok ? { bp: 0, amount: r.value } : null;
  }

  function apply(): boolean {
    const next = parse(text);
    if (!next) {
      error = t('input.error.format');
      return false;
    }
    error = '';
    mode = next.amount > 0 ? 'amount' : next.bp > 0 ? 'pct' : null;
    previous = next;
    onchange(next.bp, next.amount);
    text = next.amount > 0 ? formatAmount(next.amount) : next.bp > 0 ? formatPct(next.bp) : '';
    return true;
  }

  function onkeydown(e: KeyboardEvent): void {
    // Ctrl+Enter belongs to the dialog: it accepts warnings.
    if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      if (apply()) onenter?.();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      text = previous.amount > 0 ? formatAmount(previous.amount) : formatPct(previous.bp);
      error = '';
      editing = false;
      if (previous.bp !== bp || previous.amount !== amount) onchange(previous.bp, previous.amount);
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
    placeholder={t('input.discountPlaceholder')}
    onfocus={() => {
      editing = true;
      if (error === '') text = display();
    }}
    oninput={(e) => {
      text = (e.currentTarget as HTMLInputElement).value;
      error = '';
    }}
    onblur={() => {
      editing = false;
      apply();
    }}
    {onkeydown}
  />
  {#if mode}
    <span class="mode">{mode === 'pct' ? t('input.discountPct') : t('input.discountAmount')}</span>
  {/if}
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
  .mode {
    position: absolute;
    right: 4px;
    bottom: -17px;
    font-size: calc(10px * var(--fs-scale));
    color: var(--text-muted);
    white-space: nowrap;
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
