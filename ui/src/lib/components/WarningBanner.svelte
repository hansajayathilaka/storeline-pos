<script lang="ts">
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import type { Warning } from '../api/types';
  import { formatAmount, formatQty } from '../format';
  import { t } from '../i18n';

  interface Props {
    warnings: Warning[];
    onacknowledge?: () => void;
    /** The code of an item the warning names by id only. */
    itemCode?: (itemId: number) => string | undefined;
  }
  let { warnings, onacknowledge, itemCode }: Props = $props();

  const moneyKeys = new Set(['limit', 'balance', 'new_amount', 'overdue', 'advance']);
  const qtyKeys = new Set(['on_hand', 'qty', 'shortfall']);
  const labels: Record<string, string> = {
    on_hand: t('warning.onHand'),
    shortfall: t('warning.shortfall'),
    balance: t('warning.balance'),
    advance: t('warning.advance'),
  };

  function detail(key: string, value: string | number | undefined): string {
    if (value === undefined || value === '') return '';
    if (key === 'item_id') return itemCode?.(Number(value)) ?? `${key} ${value}`;
    const label = labels[key] ?? key;
    if (typeof value !== 'number') return `${label} ${value}`;
    if (moneyKeys.has(key)) return `${label} ${formatAmount(value)}`;
    if (qtyKeys.has(key)) return `${label} ${formatQty(value)}`;
    return `${label} ${value}`;
  }
</script>

{#if warnings.length > 0}
  <div class="banner" role="alert" aria-live="assertive">
    <ul>
      {#each warnings as w (w.key)}
        <li>
          <AlertTriangle size={16} />
          <span>{w.message}</span>
          <span class="details">
            {#each Object.entries(w.details) as [k, v] (k)}
              <span class="d">{detail(k, v)}</span>
            {/each}
          </span>
        </li>
      {/each}
    </ul>
    {#if onacknowledge}
      <button class="btn ack" onclick={onacknowledge}>
        {t('warning.acknowledge')} <kbd>Ctrl+Enter</kbd>
      </button>
    {/if}
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    margin: 0 var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--warning);
    border-left-width: 4px;
    border-radius: var(--radius);
    background: var(--warning-bg);
    color: var(--warning);
    font-size: var(--fs-small);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .details {
    display: inline-flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    color: var(--warning);
    opacity: 0.9;
  }
  .d {
    font-family: var(--font-mono);
    font-size: calc(11px * var(--fs-scale));
  }
  .ack {
    flex: none;
    border-color: var(--warning);
    background: var(--surface);
    color: var(--text);
  }
</style>
