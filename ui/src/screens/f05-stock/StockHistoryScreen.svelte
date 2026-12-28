<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { ItemSearchHit, StockHistoryRow } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LookupField, { type LookupOption } from '../../lib/components/LookupField.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { stockHistoryKeys } from './stockHistory.keys';
  import { StockHistoryState } from './stockHistory.state.svelte';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const vm = new StockHistoryState(
    untrack(() => tab.state),
    businessDate,
    untrack(() => tab.params),
  );
  const canSeeCost = $derived(vm.result?.can_see_cost ?? session.can('items.view_cost'));
  let tableEl: HTMLElement | undefined = $state();
  let lookup = $state<{ focus: () => void }>();

  onMount(() => {
    if (vm.itemId !== null) void vm.run();
  });

  $effect(() =>
    keys.mount(
      'screen',
      stockHistoryKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor((vm.result?.rows.length ?? 1) - 1);
          void focusRow();
        },
        openSource: () => void openSource(vm.result?.rows[vm.cursor]),
        refresh: () => void vm.run(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
        filters: () => focusFirstFilter(),
      }),
    ),
  );

  function focusFirstFilter(): void {
    tableEl?.closest('section')?.querySelector<HTMLInputElement>('input')?.focus();
  }

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  async function searchItems(query: string): Promise<LookupOption[]> {
    const hits = await api.items.search({ query, limit: 20 });
    return hits.map((h: ItemSearchHit) => ({
      id: h.id,
      code: h.code,
      description: h.description,
      meta: h.make,
      on_hand: h.on_hand,
    }));
  }

  async function openSource(row: StockHistoryRow | undefined): Promise<void> {
    if (!row) return;
    try {
      if (row.source_type === 'GRN') {
        const grn = await api.grn.get({ number: row.source_no });
        await openScreen('grn.new', { id: grn.id }, grn.number);
      } else if (row.source_type === 'INVOICE' || row.source_type === 'INVOICE_VOID') {
        const invoice = await api.sales.get({ number: row.source_no });
        await openScreen('sales.invoice.view', { id: invoice.id }, invoice.number);
      } else {
        toasts.show(t('stk.noSource'), 'info');
      }
    } catch {
      toasts.show(t('stk.sourceMissing'), 'warning');
    }
  }

  const shownCols = $derived(canSeeCost ? 9 : 7);
</script>

<section class="history">
  <header>
    <div>
      <h1>{t('stk.historyTitle')}</h1>
      <p class="muted">
        {#if vm.result}
          {vm.result.code} · {vm.result.description}
        {:else}
          {t('stk.historySubtitle')}
        {/if}
      </p>
    </div>
    <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('stk.item')}</span>
      <LookupField
        bind:this={lookup}
        label={t('stk.item')}
        placeholder={t('stk.chooseItem')}
        search={searchItems}
        onpick={(o) => void vm.select(o.id)}
      />
    </label>
    <label>
      <span class="th">{t('invoices.from')}</span>
      <DateInput
        label={t('invoices.from')}
        value={vm.from}
        {businessDate}
        onchange={(v) => (vm.from = v)}
        onenter={() => void vm.run()}
      />
    </label>
    <label>
      <span class="th">{t('invoices.to')}</span>
      <DateInput
        label={t('invoices.to')}
        value={vm.to}
        {businessDate}
        onchange={(v) => (vm.to = v)}
        onenter={() => void vm.run()}
      />
    </label>
    <button class="btn btn-primary" onclick={() => void vm.run()}>
      {t('invoices.run')} <kbd>Enter</kbd>
    </button>
  </div>

  <ErrorPanel message={vm.error} />

  {#if vm.result}
    <div class="summary">
      <div>
        <span class="th">{t('stk.opening')}</span>
        <span class="num">{formatQty(vm.result.opening_qty)}</span>
      </div>
      <div>
        <span class="th">{t('stk.closing')}</span>
        <span class="num big" class:neg={vm.result.closing_qty < 0}>
          {formatQty(vm.result.closing_qty)}
        </span>
      </div>
      <div>
        <span class="th">{t('stk.movements')}</span>
        <span class="num">{vm.result.rows.length}</span>
      </div>
    </div>

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('catalog.date')}</th>
            <th>{t('stk.type')}</th>
            <th class="num">{t('stk.qty')}</th>
            {#if canSeeCost}<th class="num">{t('stk.unitCost')}</th>{/if}
            {#if canSeeCost}<th class="num">{t('stk.value')}</th>{/if}
            <th class="num">{t('stk.running')}</th>
            <th>{t('stk.source')}</th>
            <th>{t('stk.party')}</th>
          </tr>
        </thead>
        <tbody bind:this={tableEl}>
          {#each vm.result.rows as row, i (row.id)}
            <tr
              data-row={i}
              tabindex={i === vm.cursor ? 0 : -1}
              class:cur={i === vm.cursor}
              onfocus={() => (vm.cursor = i)}
              onclick={() => void openSource(row)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void openSource(row);
                }
              }}
            >
              <td class="mono">{formatDate(row.business_date)}</td>
              <td>{t(`stk.movement.${row.type}`)}</td>
              <td class="num mono" class:neg={row.qty < 0}>
                {row.qty > 0 ? '+' : ''}{formatQty(row.qty)}
              </td>
              {#if canSeeCost}
                <td class="num mono">{formatMoney(row.unit_cost)}</td>
                <td class="num mono">{row.value !== undefined ? formatMoney(row.value) : '—'}</td>
              {/if}
              <td class="num mono" class:neg={row.running_balance < 0}>
                {formatQty(row.running_balance)}
              </td>
              <td class="mono muted">{row.source_no}</td>
              <td class="trunc">{row.party_name || '—'}</td>
            </tr>
          {:else}
            <tr><td colspan={shownCols} class="empty">{t('stk.noMovements')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <p class="muted choose">{t('stk.choosePrompt')}</p>
  {/if}

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('legend.openSource')} · <kbd>F5</kbd>
    {t('legend.run')} · <kbd>Alt+F</kbd>
    {t('legend.filters')}
  </p>
</section>

<style>
  .history {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 1;
    min-width: 220px;
  }
  .summary {
    display: flex;
    gap: var(--sp-6);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .summary > div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .big {
    font-size: calc(18px * var(--fs-scale));
    font-weight: 650;
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0 var(--sp-3);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tbody tr {
    cursor: pointer;
  }
  .neg {
    color: var(--danger);
  }
  .trunc {
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .choose {
    padding: var(--sp-6);
    text-align: center;
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
