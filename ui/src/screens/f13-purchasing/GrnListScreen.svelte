<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { GrnListRow, PrintKind, Supplier } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { grnListKeys } from './grnList.keys';
  import { GrnListState } from './grnList.state.svelte';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const list = new GrnListState(
    untrack(() => tab.state),
    businessDate,
  );
  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let suppliers = $state.raw<Supplier[]>([]);

  onMount(() => {
    void list.run();
    void api.suppliers
      .search({ query: '', limit: 200 })
      .then((s) => (suppliers = s))
      .catch(() => (suppliers = []));
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      grnListKeys({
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
        create: () => void create(),
        refresh: () => void list.run(),
        print: () => void printSelected(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function create(): Promise<void> {
    await openScreen('grn.new');
  }

  async function open(row: GrnListRow | undefined): Promise<void> {
    if (!row) return;
    if (row.status === 'DRAFT') {
      await openScreen('grn.new', row.draft ? { draft: row.draft } : {});
    } else if (row.id !== null) {
      await openScreen('grn.new', { id: row.id }, row.number);
    }
  }

  async function printSelected(): Promise<void> {
    const row = list.rows[list.cursor];
    if (!row) return;
    if (row.status === 'DRAFT' || row.id === null) {
      toasts.show(t('grnDoc.printAfterPost'), 'warning');
      return;
    }
    await list.previewSelected('DOT_MATRIX');
  }

  /** The GRN the preview shows (the cursor cannot move while it is open). */
  const shownGrn = (): number => {
    const id = list.preview?.doc_id;
    if (id === undefined) throw new Error('no GRN shown');
    return id;
  };
  const doPrint = (kind: PrintKind) => api.grn.print({ grn_id: shownGrn(), kind });
  const doPreview = (kind: PrintKind) =>
    api.sales.preview({ doc_type: 'GRN', doc_id: shownGrn(), kind });
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('grnList.title')}</h1>
      <p class="muted">{t('grnList.subtitle')}</p>
    </div>
    <div class="actions">
      <button class="btn btn-primary" onclick={() => void create()}>
        {t('grnList.new')} <kbd>Ins</kbd>
      </button>
      <button class="btn" onclick={() => void list.run()}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
    </div>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('grnList.query')}</span>
      <input
        bind:this={queryEl}
        class="input"
        placeholder={t('grnList.queryPlaceholder')}
        bind:value={list.query}
        oninput={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('grnDoc.supplier')}</span>
      <select
        class="input"
        value={list.supplierId ?? ''}
        onchange={(e) => {
          list.supplierId = e.currentTarget.value === '' ? null : Number(e.currentTarget.value);
          void list.run();
        }}
      >
        <option value="">{t('grnList.allSuppliers')}</option>
        {#each suppliers as s (s.id)}<option value={s.id}>{s.code} · {s.name}</option>{/each}
      </select>
    </label>
    <label>
      <span class="th">{t('invoices.from')}</span>
      <DateInput
        label={t('invoices.from')}
        value={list.from}
        {businessDate}
        onchange={(v) => {
          list.from = v;
          void list.run();
        }}
        onenter={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('invoices.to')}</span>
      <DateInput
        label={t('invoices.to')}
        value={list.to}
        {businessDate}
        onchange={(v) => {
          list.to = v;
          void list.run();
        }}
        onenter={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('invoices.status')}</span>
      <select
        class="input"
        bind:value={list.status}
        onchange={() => void list.run()}
        aria-label={t('invoices.status')}
      >
        <option value="ALL">{t('grnList.statusAll')}</option>
        <option value="DRAFT">{t('grnList.statusDraft')}</option>
        <option value="POSTED">{t('grnList.statusPosted')}</option>
      </select>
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
          <th>{t('grnDoc.number')}</th>
          <th>{t('catalog.date')}</th>
          <th>{t('grnDoc.supplier')}</th>
          <th>{t('grnDoc.invoiceNo')}</th>
          <th class="num">{t('grnDoc.items')}</th>
          <th class="num">{t('grnDoc.grandTotal')}</th>
          <th>{t('invoices.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as row, i (row.draft_id ?? row.id ?? i)}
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
            <td class="mono">{row.status === 'DRAFT' ? t('grnDoc.draftTag') : row.number}</td>
            <td class="mono">{formatDate(row.business_date)}</td>
            <td>{row.supplier_name || '—'}</td>
            <td class="mono">{row.supplier_invoice_no || '—'}</td>
            <td class="num">{row.item_count}</td>
            <td class="num mono">{formatMoney(row.grand_total)}</td>
            <td>
              <span
                class="pill"
                class:posted={row.status === 'POSTED'}
                class:draft={row.status === 'DRAFT'}
              >
                {row.status === 'POSTED' ? t('grnList.statusPosted') : t('grnList.statusDraft')}
              </span>
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="7" class="empty">
              {list.loading ? t('common.loading') : t('grnList.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('grnList.open')} · <kbd>Ins</kbd>
    {t('grnList.new')} · <kbd>F8</kbd>
    {t('legend.print')} · <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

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
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 1;
    min-width: 200px;
  }
  .filters select {
    min-width: 160px;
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
  }
  .pill.posted {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.draft {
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
