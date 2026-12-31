<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { SalesInvoice, SalesReturn, ReturnReason } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { returnKeys } from './returns.keys';
  import { ReturnsState, type ReturnMode } from './returns.state.svelte';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const vm = new ReturnsState(
    untrack(() => tab.state),
    businessDate,
  );

  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let noteEl: HTMLInputElement | undefined = $state();

  let pickerOpen = $state(false);
  let pickerQuery = $state('');
  let pickerRows = $state.raw<SalesInvoice[]>([]);
  let pickerIndex = $state(0);
  let pickerError = $state('');

  const mode = $derived<ReturnMode>(vm.mode);

  const REASONS: ReturnReason[] = ['WRONG_PART', 'DEFECTIVE', 'NOT_NEEDED', 'WARRANTY', 'OTHER'];

  onMount(() => {
    void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      returnKeys({
        mode: () => vm.mode,
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(vm.rows.length - 1);
          void focusRow();
        },
        open: () => vm.open(vm.rows[vm.cursor]),
        newReturn: () => void openPicker(),
        run: () => void vm.run(),
        post: () => void post(),
        back: () => vm.backToList(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  async function openPicker(): Promise<void> {
    pickerOpen = true;
    pickerQuery = '';
    pickerIndex = 0;
    pickerError = '';
    await searchInvoices();
  }

  async function searchInvoices(): Promise<void> {
    try {
      pickerRows = await api.sales.search({
        query: pickerQuery.trim() || undefined,
        status: 'POSTED',
        limit: 30,
      });
      pickerIndex = Math.min(pickerIndex, Math.max(0, pickerRows.length - 1));
    } catch (e) {
      pickerError = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async function pick(invoice: SalesInvoice | undefined): Promise<void> {
    if (!invoice) return;
    const ok = await vm.start(invoice.id);
    if (ok) {
      pickerOpen = false;
      await tick();
      noteEl?.focus();
    }
  }

  async function post(): Promise<void> {
    if (!inputsReady()) return;
    const posted = await vm.post();
    if (posted) toasts.show(t('ret.posted', { number: posted.number }), 'success');
  }

  function pickerKey(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      pickerIndex = Math.min(pickerRows.length - 1, pickerIndex + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      pickerIndex = Math.max(0, pickerIndex - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void pick(pickerRows[pickerIndex]);
    }
  }
</script>

{#if mode === 'list'}
  <section class="page">
    <header>
      <div>
        <h1>{t('ret.title')}</h1>
        <p class="muted">{t('ret.subtitle')}</p>
      </div>
      <button class="btn btn-primary" onclick={() => void openPicker()}>
        {t('ret.new')} <kbd>F2</kbd>
      </button>
    </header>

    <div class="filters">
      <label class="grow">
        <span class="th">{t('ret.query')}</span>
        <input
          bind:this={queryEl}
          class="input"
          placeholder={t('ret.queryPlaceholder')}
          bind:value={vm.filters.query}
          oninput={() => void vm.run()}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void vm.run();
            }
          }}
        />
      </label>
      <label>
        <span class="th">{t('ret.from')}</span>
        <DateInput
          label={t('ret.from')}
          value={vm.filters.from}
          {businessDate}
          onchange={(v) => {
            vm.filters.from = v;
            void vm.run();
          }}
        />
      </label>
      <label>
        <span class="th">{t('ret.to')}</span>
        <DateInput
          label={t('ret.to')}
          value={vm.filters.to}
          {businessDate}
          onchange={(v) => {
            vm.filters.to = v;
            void vm.run();
          }}
        />
      </label>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>

    <ErrorPanel message={vm.error} />

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('ret.number')}</th>
            <th>{t('ret.date')}</th>
            <th>{t('ret.invoice')}</th>
            <th>{t('ret.customer')}</th>
            <th>{t('ret.refund')}</th>
            <th class="num">{t('ret.net')}</th>
          </tr>
        </thead>
        <tbody bind:this={tableEl}>
          {#each vm.rows as row, i (row.id)}
            <tr
              data-row={i}
              tabindex={i === vm.cursor ? 0 : -1}
              class:cur={i === vm.cursor}
              onfocus={() => (vm.cursor = i)}
              onclick={() => vm.open(row)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  vm.open(row);
                }
              }}
            >
              <td class="mono">{row.number}</td>
              <td class="mono">{formatDate(row.business_date)}</td>
              <td class="mono">{row.original_invoice_no ?? '—'}</td>
              <td>{row.customer_name}</td>
              <td>{t(`ret.method.${row.refund_method}`)}</td>
              <td class="num mono">{formatMoney(row.net_total)}</td>
            </tr>
          {:else}
            <tr>
              <td colspan="6" class="empty">
                {vm.loading ? t('common.loading') : t('ret.empty')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <p class="muted hint">
      <kbd>↑↓</kbd> · <kbd>Enter</kbd>
      {t('legend.open')} · <kbd>F2</kbd>
      {t('ret.new')}
    </p>
  </section>
{:else if mode === 'edit' && vm.draft}
  <section class="page doc">
    <header class="head">
      <div class="field">
        <span class="th">{t('ret.originalInvoice')}</span>
        <span class="mono value">{vm.draft.original_invoice_no}</span>
      </div>
      <div class="field grow">
        <span class="th">{t('ret.customer')}</span>
        <span class="value">{vm.draft.customer_name}</span>
      </div>
      <label class="field">
        <span class="th">{t('ret.reason')}</span>
        <select
          class="input"
          aria-label={t('ret.reason')}
          value={vm.draft.reason}
          onchange={(e) =>
            vm.setReason((e.currentTarget as HTMLSelectElement).value as ReturnReason)}
        >
          {#each REASONS as reason (reason)}
            <option value={reason}>{t(`ret.reason.${reason}`)}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="th">{t('ret.refund')}</span>
        <select
          class="input"
          aria-label={t('ret.refund')}
          value={vm.draft.refund_method}
          onchange={(e) =>
            vm.setRefund((e.currentTarget as HTMLSelectElement).value as 'CASH' | 'ACCOUNT')}
        >
          <option value="CASH">{t('ret.method.CASH')}</option>
          <option value="ACCOUNT" disabled={vm.draft.customer_id === null}>
            {t('ret.method.ACCOUNT')}
          </option>
        </select>
      </label>
      <button class="btn" onclick={() => vm.backToList()}>
        {t('legend.back')} <kbd>Esc</kbd>
      </button>
    </header>

    <ErrorPanel errors={vm.errors} message={vm.error} />

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>{t('ret.item')}</th>
            <th>{t('ret.description')}</th>
            <th class="num">{t('ret.sold')}</th>
            <th class="num">{t('ret.already')}</th>
            <th class="num">{t('ret.returnQty')}</th>
            <th>{t('ret.condition')}</th>
            <th class="num">{t('ret.amount')}</th>
          </tr>
        </thead>
        <tbody>
          {#each vm.draft.lines as line (line.line_no)}
            <tr>
              <td class="mono">{line.line_no}</td>
              <td class="mono">{line.item_code}</td>
              <td>{line.description}</td>
              <td class="num">{formatQty(line.sold_qty)}</td>
              <td class="num">{formatQty(line.already_returned)}</td>
              <td class="num cell">
                <QtyInput
                  label={t('ret.qtyFor', { item: line.item_code })}
                  value={line.return_qty}
                  onchange={(v) => vm.setQty(line.line_no, v)}
                />
              </td>
              <td>
                <select
                  class="input compact"
                  aria-label={t('ret.conditionFor', { item: line.item_code })}
                  value={line.condition}
                  onchange={(e) =>
                    vm.setCondition(
                      line.line_no,
                      (e.currentTarget as HTMLSelectElement).value as 'RESTOCK' | 'DAMAGED',
                    )}
                >
                  <option value="RESTOCK">{t('ret.condition.RESTOCK')}</option>
                  <option value="DAMAGED">{t('ret.condition.DAMAGED')}</option>
                </select>
              </td>
              <td class="num mono">{formatMoney(line.amount)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="foot">
      <label class="notes">
        <span class="th">{t('ret.note')}</span>
        <input
          bind:this={noteEl}
          class="input"
          value={vm.draft.note}
          aria-label={t('ret.note')}
          oninput={(e) => vm.setNote((e.currentTarget as HTMLInputElement).value)}
        />
      </label>
      <div class="totals">
        <div>
          <dt>{t('ret.net')}</dt>
          <dd class="num">{formatMoney(vm.totals?.net_total ?? 0)}</dd>
        </div>
        <div>
          <dt>{t('ret.cost')}</dt>
          <dd class="num">{formatMoney(vm.totals?.cost_total ?? 0)}</dd>
        </div>
        <div>
          <dt>{t('ret.refundAmount')}</dt>
          <dd class="num big">{formatMoney(vm.totals?.refund_amount ?? 0)}</dd>
        </div>
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void post()}>
          {vm.busy ? t('common.wait') : t('ret.post')} <kbd>F5</kbd>
        </button>
      </div>
    </div>
  </section>
{:else if mode === 'view' && vm.viewing}
  {@const row: SalesReturn = vm.viewing}
  <section class="page">
    <header>
      <div>
        <h1 class="mono">{row.number}</h1>
        <p class="muted">
          {t('ret.originalInvoice')}
          {row.original_invoice_no} · {row.customer_name} ·
          {t(`ret.reason.${row.reason}`)} · {t(`ret.method.${row.refund_method}`)}
        </p>
      </div>
      <div class="tools">
        <button class="btn" onclick={() => vm.backToList()}>
          {t('legend.back')} <kbd>Esc</kbd>
        </button>
      </div>
    </header>

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>{t('ret.item')}</th>
            <th>{t('ret.description')}</th>
            <th class="num">{t('ret.returnQty')}</th>
            <th>{t('ret.condition')}</th>
            <th class="num">{t('ret.amount')}</th>
          </tr>
        </thead>
        <tbody>
          {#each row.lines as line (line.line_no)}
            <tr>
              <td class="mono">{line.line_no}</td>
              <td class="mono">{line.item_code}</td>
              <td>{line.description}</td>
              <td class="num">{formatQty(line.return_qty)}</td>
              <td>{t(`ret.condition.${line.condition}`)}</td>
              <td class="num mono">{formatMoney(line.amount)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="totals flat">
      <div>
        <dt>{t('ret.net')}</dt>
        <dd class="num big">{formatMoney(row.net_total)}</dd>
      </div>
    </div>
  </section>
{:else}
  <p class="muted loading">{t('common.loading')}</p>
{/if}

{#if pickerOpen}
  <Modal
    label={t('ret.pickInvoice')}
    width={620}
    top
    onbackdrop={() => (pickerOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (pickerOpen = false), legend: 'legend.close' }]}
  >
    <div class="picker">
      <h2>{t('ret.pickInvoice')}</h2>
      <input
        class="input"
        data-autofocus
        aria-label={t('ret.pickInvoice')}
        placeholder={t('ret.pickInvoicePlaceholder')}
        bind:value={pickerQuery}
        oninput={() => void searchInvoices()}
        onkeydown={pickerKey}
      />
      <ErrorPanel message={pickerError} />
      <div class="pickerlist" role="listbox" aria-label={t('ret.pickInvoice')}>
        {#each pickerRows as inv, i (inv.id)}
          <button
            class="prow"
            class:sel={i === pickerIndex}
            role="option"
            aria-selected={i === pickerIndex}
            onclick={() => void pick(inv)}
          >
            <span class="mono">{inv.number}</span>
            <span class="mono">{formatDate(inv.business_date)}</span>
            <span>{inv.customer_name}</span>
            <span class="num mono">{formatMoney(inv.totals.net_total)}</span>
          </button>
        {:else}
          <p class="muted empty">{t('ret.noInvoices')}</p>
        {/each}
      </div>
    </div>
  </Modal>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-height: 0;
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
    flex: 1 1 150px;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 2 1 260px;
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
  .cell :global(.input) {
    height: 26px;
    width: 96px;
    text-align: right;
  }
  .compact {
    height: 26px;
    width: 120px;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .head {
    flex-wrap: wrap;
    align-items: flex-end;
    padding-bottom: var(--sp-2);
    border-bottom: 1px solid var(--border);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .field.grow {
    flex: 1;
    min-width: 180px;
  }
  .value {
    height: var(--input-h);
    line-height: var(--input-h);
  }
  .foot {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .notes {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }
  .totals {
    display: flex;
    flex-direction: column;
    width: 280px;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .totals.flat {
    width: auto;
    align-self: flex-end;
    min-width: 280px;
  }
  .totals > div {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
  }
  .big {
    font-size: var(--fs-total);
    font-weight: 650;
  }
  .tools {
    display: flex;
    gap: var(--sp-2);
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
  }
  .pickerlist {
    display: flex;
    flex-direction: column;
    max-height: 320px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .prow {
    display: grid;
    grid-template-columns: 110px 96px 1fr 110px;
    gap: var(--sp-2);
    align-items: center;
    min-height: 30px;
    padding: 2px var(--sp-3);
    border: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .prow.sel {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
