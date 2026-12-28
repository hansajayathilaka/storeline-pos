<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { Customer, SalesInvoice } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import CustomerSearchModal from './CustomerSearchModal.svelte';
  import { invoiceListKeys } from './invoices.keys';
  import { InvoicesState } from './invoices.state.svelte';

  let { tab }: ScreenProps = $props();
  const saved = untrack(() => tab.state);
  const businessDate = session.businessDate;
  const list = new InvoicesState(saved, businessDate);
  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let customerOpen = $state(false);

  onMount(() => {
    void list.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      invoiceListKeys({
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
        reprint: () => {
          const inv = list.rows[list.cursor];
          if (inv) void list.reprint(inv);
        },
        run: () => void list.run(),
        focusFilters: () => queryEl?.focus(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function open(invoice: SalesInvoice | undefined): Promise<void> {
    if (!invoice) return;
    await openScreen('sales.invoice.view', { id: invoice.id }, invoice.number);
  }

  async function pickCustomer(c: Customer | null): Promise<void> {
    if (!c) {
      list.clearCustomer();
    } else {
      list.filters.customer_id = c.id;
      list.filters.customer_name = `${c.code} · ${c.name}`;
    }
    await list.run();
  }

  function statusClass(inv: SalesInvoice): string {
    return inv.status === 'VOID' ? 'void' : 'posted';
  }

  async function doPrint(kind: Parameters<typeof list.reprint>[1]) {
    const inv = list.rows[list.cursor];
    if (inv) await list.reprint(inv, kind);
    if (!list.preview) throw new Error('print failed');
    return list.preview;
  }

  async function doPreview(kind: Parameters<typeof list.switchPreview>[0]) {
    await list.switchPreview(kind);
    if (!list.preview) throw new Error('preview failed');
    return list.preview;
  }
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('invoices.title')}</h1>
      <p class="muted">{t('invoices.subtitle')}</p>
    </div>
    <button class="btn" onclick={() => void list.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('invoices.query')}</span>
      <input
        bind:this={queryEl}
        class="input"
        placeholder={t('invoices.queryPlaceholder')}
        bind:value={list.filters.query}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void list.run();
          }
        }}
        oninput={() => void list.run()}
      />
    </label>
    <label class="lookup-label">
      <span class="th">{t('invoices.customer')}</span>
      <button class="btn lookup" onclick={() => (customerOpen = true)}>
        <span class:empty={list.filters.customer_id === null}>
          {list.filters.customer_name || t('invoices.allCustomers')}
        </span>
        <kbd>Alt+C</kbd>
      </button>
    </label>
    <label>
      <span class="th">{t('invoices.from')}</span>
      <DateInput
        label={t('invoices.from')}
        value={list.filters.from}
        {businessDate}
        onchange={(v) => {
          list.filters.from = v;
          void list.run();
        }}
        onenter={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('invoices.to')}</span>
      <DateInput
        label={t('invoices.to')}
        value={list.filters.to}
        {businessDate}
        onchange={(v) => {
          list.filters.to = v;
          void list.run();
        }}
        onenter={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('invoices.status')}</span>
      <select
        class="input"
        bind:value={list.filters.status}
        onchange={() => void list.run()}
        aria-label={t('invoices.status')}
      >
        <option value="ALL">{t('invoices.statusAll')}</option>
        <option value="POSTED">{t('invoices.statusPosted')}</option>
        <option value="VOID">{t('invoices.statusVoid')}</option>
      </select>
    </label>
    <label class="amount">
      <span class="th">{t('invoices.min')}</span>
      <MoneyInput
        label={t('invoices.min')}
        value={list.filters.min_amount}
        onchange={(v) => {
          list.filters.min_amount = v;
          void list.run();
        }}
      />
    </label>
    <label class="amount">
      <span class="th">{t('invoices.max')}</span>
      <MoneyInput
        label={t('invoices.max')}
        value={list.filters.max_amount}
        onchange={(v) => {
          list.filters.max_amount = v;
          void list.run();
        }}
      />
    </label>
    <button class="btn btn-primary" onclick={() => void list.run()}>
      {t('invoices.run')} <kbd>Enter</kbd>
    </button>
  </div>

  <ErrorPanel message={list.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('invoices.number')}</th>
          <th>{t('invoices.date')}</th>
          <th>{t('invoices.customer')}</th>
          <th class="num">{t('invoices.net')}</th>
          <th class="num">{t('invoices.printed')}</th>
          <th>{t('invoices.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as inv, i (inv.id)}
          <tr
            data-row={i}
            tabindex={i === list.cursor ? 0 : -1}
            class:cur={i === list.cursor}
            onfocus={() => (list.cursor = i)}
            onclick={() => void open(inv)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void open(inv);
              }
            }}
          >
            <td class="mono">{inv.number}</td>
            <td class="mono">{formatDate(inv.business_date)}</td>
            <td>{inv.customer_name}</td>
            <td class="num mono">{formatMoney(inv.totals.net_total)}</td>
            <td class="num">{inv.printed_count}</td>
            <td>
              <span class="pill {statusClass(inv)}">
                {inv.status === 'VOID' ? t('invoices.statusVoid') : t('invoices.statusPosted')}
              </span>
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="6" class="empty">
              {list.loading ? t('common.loading') : t('invoices.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> &nbsp;·&nbsp; <kbd>Enter</kbd>
    {t('invoices.open')} &nbsp;·&nbsp; <kbd>F8</kbd>
    {t('invoices.reprint')} &nbsp;·&nbsp; <kbd>Alt+F</kbd>
    {t('legend.filters')}
  </p>
</section>

{#if customerOpen}
  <CustomerSearchModal
    onclose={() => (customerOpen = false)}
    onpick={(c) => void pickCustomer(c)}
  />
{/if}

{#if list.preview}
  <PrintPreview
    preview={list.preview}
    onprint={doPrint}
    onpreview={doPreview}
    onclose={() => (list.preview = null)}
  />
{/if}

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
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex: 1 1 140px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .filters label.grow {
    flex: 2 1 260px;
  }
  .filters label.lookup-label {
    flex: 2 1 260px;
  }
  .filters .amount {
    flex: 1 1 110px;
    min-width: 0;
  }
  .filters > .btn-primary {
    flex: 0 0 auto;
  }
  .lookup {
    justify-content: space-between;
    min-width: 0;
    height: 32px;
  }
  .lookup .empty {
    color: var(--text-muted);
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
  .pill {
    display: inline-block;
    padding: 0 6px;
    border-radius: 3px;
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
    letter-spacing: 0.05em;
  }
  .pill.posted {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.void {
    background: var(--danger-bg);
    color: var(--danger);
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
