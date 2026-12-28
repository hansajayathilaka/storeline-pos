<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { RefData, StockOnHandRow } from '../../lib/api/types';
  import { formatMoney, formatQty } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { inventoryKeys } from './inventory.keys';
  import { InventoryState } from './inventory.state.svelte';

  let { tab }: ScreenProps = $props();
  const list = new InventoryState(untrack(() => tab.state));
  const canSeeCost = $derived(session.can('items.view_cost'));
  let searchEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let refdata = $state.raw<RefData | null>(null);

  onMount(() => {
    void list.run();
    void api.refdata
      .list()
      .then((r) => (refdata = r))
      .catch(() => (refdata = null));
    queueMicrotask(() => searchEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      inventoryKeys({
        move: (d) => {
          list.setCursor(list.cursor + d);
          void focusRow();
        },
        first: () => {
          list.setCursor(0);
          void focusRow();
        },
        last: () => {
          list.setCursor(list.rows.length - 1);
          void focusRow();
        },
        open: () => void open(list.rows[list.cursor]),
        refresh: () => void list.run(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
        filters: () => searchEl?.focus(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function open(row: StockOnHandRow | undefined): Promise<void> {
    if (!row) return;
    await openScreen(
      'stock.history',
      { id: row.item_id, item_id: row.item_id },
      `${t('screen.stockHistory')} · ${row.code}`,
    );
  }

  const shownCols = $derived(canSeeCost ? 8 : 7);
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('inventory.title')}</h1>
      <p class="muted">{t('inventory.subtitle')}</p>
    </div>
    <button class="btn" onclick={() => void list.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('inventory.search')}</span>
      <input
        bind:this={searchEl}
        class="input"
        placeholder={t('inventory.searchPlaceholder')}
        bind:value={list.query}
        oninput={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('catalog.category')}</span>
      <select class="input" bind:value={list.category} onchange={() => void list.run()}>
        <option value="">{t('catalog.all')}</option>
        {#each refdata?.categories ?? [] as c (c.code)}<option value={c.name}>
            {c.name}
          </option>{/each}
      </select>
    </label>
    <label>
      <span class="th">{t('catalog.make')}</span>
      <select class="input" bind:value={list.make} onchange={() => void list.run()}>
        <option value="">{t('catalog.all')}</option>
        {#each refdata?.makes ?? [] as m (m.id)}<option value={m.name}>{m.name}</option>{/each}
      </select>
    </label>
    <label class="chk">
      <input type="checkbox" bind:checked={list.lowOnly} onchange={() => void list.run()} />
      {t('inventory.lowOnly')}
    </label>
  </div>

  <ErrorPanel message={list.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('catalog.col.code')}</th>
          <th>{t('catalog.col.description')}</th>
          <th>{t('catalog.category')}</th>
          <th class="num">{t('inventory.onHand')}</th>
          <th class="num">{t('inventory.reorderLevel')}</th>
          <th>{t('inventory.status')}</th>
          {#if canSeeCost}<th class="num">{t('inventory.fifoValue')}</th>{/if}
          <th>{t('catalog.col.make')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as row, i (row.item_id)}
          <tr
            data-row={i}
            tabindex={i === list.cursor ? 0 : -1}
            class:cur={i === list.cursor}
            onfocus={() => (list.cursor = i)}
            onclick={() => void open(row)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void open(row);
              }
            }}
          >
            <td class="mono">{row.code}</td>
            <td>{row.description}</td>
            <td class="muted">{row.category}</td>
            <td class="num mono" class:neg={row.negative}>{formatQty(row.on_hand)}</td>
            <td class="num mono">{formatQty(row.reorder_level)}</td>
            <td>
              {#if row.negative}
                <span class="pill neg">{t('inventory.negative')}</span>
              {:else if row.below_reorder}
                <span class="pill low">{t('inventory.low')}</span>
              {/if}
            </td>
            {#if canSeeCost}
              <td class="num mono">
                {row.fifo_value !== undefined ? formatMoney(row.fifo_value) : '—'}
              </td>
            {/if}
            <td class="muted">{row.make}</td>
          </tr>
        {:else}
          <tr>
            <td colspan={shownCols} class="empty">
              {list.loading ? t('common.loading') : t('inventory.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('inventory.openHistory')} · <kbd>F5</kbd>
    {t('legend.refresh')} · <kbd>Alt+F</kbd>
    {t('legend.filters')}
  </p>
</section>

<style>
  .list {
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
  .filters select {
    min-width: 130px;
  }
  .chk {
    flex-direction: row !important;
    align-items: center;
    height: var(--input-h);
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
  .pill {
    display: inline-block;
    padding: 0 6px;
    border-radius: 3px;
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
  }
  .pill.neg {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .pill.low {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
