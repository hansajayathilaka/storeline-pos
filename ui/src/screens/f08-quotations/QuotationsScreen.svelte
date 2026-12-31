<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import { newRequestId } from '../../lib/util/requestId';
  import ReasonDialog from '../../lib/components/ReasonDialog.svelte';
  import TextPrintDialog from '../../lib/components/TextPrintDialog.svelte';
  import type { Customer, Item, Quotation } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { itemMeta } from '../../lib/catalog/vehicles';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { documentText } from '../../lib/print/documentText';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LineGrid from '../../lib/components/LineGrid.svelte';
  import LookupField, { type LookupOption } from '../../lib/components/LookupField.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import CustomerSearchModal from '../f06-sales/CustomerSearchModal.svelte';
  import ItemSearchModal from '../f06-sales/ItemSearchModal.svelte';
  import { quotationKeys } from './quotations.keys';
  import { QuotationsState, type QuotationMode } from './quotations.state.svelte';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const vm = new QuotationsState(
    untrack(() => tab.state),
    businessDate,
  );

  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let itemOpen = $state(false);
  let customerOpen = $state(false);
  interface Focusable {
    focus: () => void;
  }
  let lookup = $state<Focusable>();
  let notesEl: HTMLInputElement | undefined = $state();

  const mode = $derived<QuotationMode>(vm.mode);

  onMount(() => {
    void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      quotationKeys({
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
        open: () => void vm.open(vm.rows[vm.cursor]),
        newQuotation: () => void vm.newQuotation(),
        run: () => void vm.run(),
        save: () => void save(),
        back: () => vm.backToList(),
        item: () => (itemOpen = true),
        customer: () => (customerOpen = true),
        convert: () => void convert(),
        print: () => void print(),
        duplicate: () => void duplicate(),
        cancel: () => startCancel(),
        issue: () => void issue(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  async function save(): Promise<void> {
    if (!inputsReady()) return;
    if (await vm.save()) {
      toasts.show(t('quot.saved'), 'success');
    }
  }

  async function convert(): Promise<void> {
    const draft = await vm.convert();
    if (draft) {
      toasts.show(t('quot.converted'), 'success');
      await openScreen('sales.invoice.new', { draft }, t('screen.invoice'));
    }
  }

  let cancelling = $state(false);
  let printed = $state.raw<{ id: number; number: string; content: string } | null>(null);

  const canCancel = (row: Quotation): boolean =>
    row.status !== 'CONVERTED' && row.status !== 'CANCELLED' && row.status !== 'DRAFT';

  async function print(): Promise<void> {
    const row = vm.viewing;
    if (!row) return;
    try {
      const content = await documentText('QUOTATION', row.id);
      printed = { id: row.id, number: row.number, content };
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    }
  }

  const canIssue = (row: Quotation): boolean =>
    row.status === 'DRAFT' && session.can('sales.quotation.*');
  let acting = $state(false);

  /**
   * F08-FR-003: the draft gets its number and can then be printed or cancelled. Price and stock
   * findings never block it (F08-BR-002), so there is no warning to accept.
   */
  async function issue(): Promise<void> {
    const row = vm.viewing;
    if (acting || !row || !canIssue(row)) return;
    acting = true;
    try {
      const issued = await api.direct('quotation_issue', { quotation_id: row.id });
      toasts.show(t('quot.issued', { number: issued.number ?? '' }), 'success');
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    } finally {
      acting = false;
    }
    // Read again after a failure too: the answer may be lost although it was issued.
    if (vm.viewing?.id === row.id) await vm.open(row);
    void vm.run();
  }

  /** The id of a copy that is not confirmed yet: trying again must not make a second one. */
  let copy: { of: number; requestId: string } | null = null;

  /** F08-FR-007: the copy is a new draft, opened for editing. */
  async function duplicate(): Promise<void> {
    const row = vm.viewing;
    if (acting || !row) return;
    acting = true;
    if (copy?.of !== row.id) copy = { of: row.id, requestId: newRequestId() };
    try {
      const made = await api.direct('quotation_duplicate', {
        client_request_id: copy.requestId,
        quotation_id: row.id,
      });
      copy = null;
      await vm.edit({ ...row, id: made.id });
      toasts.show(t('quot.duplicated'), 'success');
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    } finally {
      acting = false;
    }
  }

  function startCancel(): void {
    if (vm.viewing && canCancel(vm.viewing)) cancelling = true;
  }

  async function cancel(reason: string): Promise<void> {
    const row = vm.viewing;
    if (!row) return;
    await api.direct('quotation_cancel', { quotation_id: row.id, reason });
    cancelling = false;
    toasts.show(t('quot.cancelled', { number: row.number }), 'success');
    await vm.open(row);
    void vm.run();
  }

  async function searchItems(query: string): Promise<LookupOption[]> {
    const hits = await api.items.search({ query, limit: 20 });
    return hits.map((h) => ({
      id: h.id,
      code: h.code,
      description: h.description,
      meta: itemMeta(h, moduleOn('vehicles')),
      on_hand: h.on_hand,
      price: h.selling_price,
    }));
  }

  async function pickItem(option: LookupOption): Promise<void> {
    try {
      const item = await api.items.get(option.id);
      await vm.addItem(item, option.on_hand);
    } catch {
      toasts.show(t('invoice.itemFailed'), 'danger');
    }
  }

  function statusClass(row: Quotation): string {
    return row.status.toLowerCase();
  }
</script>

{#if mode === 'list'}
  <section class="list">
    <header>
      <div>
        <h1>{t('quot.title')}</h1>
        <p class="muted">{t('quot.subtitle')}</p>
      </div>
      <button class="btn btn-primary" onclick={() => void vm.newQuotation()}>
        {t('quot.new')} <kbd>F2</kbd>
      </button>
    </header>

    <div class="filters">
      <label class="grow">
        <span class="th">{t('quot.query')}</span>
        <input
          bind:this={queryEl}
          class="input"
          placeholder={t('quot.queryPlaceholder')}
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
        <span class="th">{t('quot.status')}</span>
        <select
          class="input"
          aria-label={t('quot.status')}
          bind:value={vm.filters.status}
          onchange={() => void vm.run()}
        >
          <option value="ALL">{t('quot.statusAll')}</option>
          <option value="DRAFT">{t('quot.status.DRAFT')}</option>
          <option value="ISSUED">{t('quot.status.ISSUED')}</option>
          <option value="CONVERTED">{t('quot.status.CONVERTED')}</option>
          <option value="EXPIRED">{t('quot.status.EXPIRED')}</option>
          <option value="CANCELLED">{t('quot.status.CANCELLED')}</option>
        </select>
      </label>
      <label>
        <span class="th">{t('quot.from')}</span>
        <DateInput
          label={t('quot.from')}
          value={vm.filters.from}
          {businessDate}
          onchange={(v) => {
            vm.filters.from = v;
            void vm.run();
          }}
        />
      </label>
      <label>
        <span class="th">{t('quot.to')}</span>
        <DateInput
          label={t('quot.to')}
          value={vm.filters.to}
          {businessDate}
          onchange={(v) => {
            vm.filters.to = v;
            void vm.run();
          }}
        />
      </label>
      <label class="amount">
        <span class="th">{t('quot.min')}</span>
        <MoneyInput
          label={t('quot.min')}
          value={vm.filters.min_amount}
          onchange={(v) => {
            vm.filters.min_amount = v;
            void vm.run();
          }}
        />
      </label>
      <label class="amount">
        <span class="th">{t('quot.max')}</span>
        <MoneyInput
          label={t('quot.max')}
          value={vm.filters.max_amount}
          onchange={(v) => {
            vm.filters.max_amount = v;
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
            <th>{t('quot.number')}</th>
            <th>{t('quot.date')}</th>
            <th>{t('quot.customer')}</th>
            <th>{t('quot.validUntil')}</th>
            <th class="num">{t('quot.total')}</th>
            <th>{t('quot.status')}</th>
          </tr>
        </thead>
        <tbody bind:this={tableEl}>
          {#each vm.rows as row, i (row.id)}
            <tr
              data-row={i}
              tabindex={i === vm.cursor ? 0 : -1}
              class:cur={i === vm.cursor}
              onfocus={() => (vm.cursor = i)}
              onclick={() => void vm.open(row)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void vm.open(row);
                }
              }}
            >
              <td class="mono">{row.number}</td>
              <td class="mono">{formatDate(row.business_date)}</td>
              <td>{row.customer_name}</td>
              <td class="mono">{formatDate(row.valid_until)}</td>
              <td class="num mono">{formatMoney(row.net_total)}</td>
              <td><span class="pill {statusClass(row)}">{t(`quot.status.${row.status}`)}</span></td>
            </tr>
          {:else}
            <tr>
              <td colspan="6" class="empty">
                {vm.loading ? t('common.loading') : t('quot.empty')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <p class="muted hint">
      <kbd>↑↓</kbd> · <kbd>Enter</kbd>
      {t('legend.open')} · <kbd>F2</kbd>
      {t('quot.new')}
    </p>
  </section>
{:else if mode === 'edit' && vm.draft}
  <section class="doc">
    <header class="head">
      <div class="field">
        <span class="th">{t('quot.kind')}</span>
        <select
          class="input"
          aria-label={t('quot.kind')}
          bind:value={vm.draft.kind}
          onchange={() => void vm.validate()}
        >
          <option value="QUOTE">{t('quot.kind.QUOTE')}</option>
          <option value="PROFORMA">{t('quot.kind.PROFORMA')}</option>
        </select>
      </div>
      <div class="field">
        <span class="th">{t('quot.date')}</span>
        <span class="mono value">{formatDate(vm.draft.business_date)}</span>
      </div>
      <div class="field grow">
        <span class="th">{t('quot.customer')}</span>
        <button class="btn lookupbtn" onclick={() => (customerOpen = true)}>
          <span class:walkin={vm.draft.customer_id === null}>
            {vm.draft.customer_id === null ? t('invoice.walkIn') : vm.draft.customer_name}
          </span>
          <kbd>F4</kbd>
        </button>
      </div>
      <div class="field">
        <span class="th">{t('quot.validUntil')}</span>
        <DateInput
          label={t('quot.validUntil')}
          value={vm.draft.valid_until}
          {businessDate}
          allowFuture
          onchange={(v) => void vm.setValidUntil(v)}
        />
      </div>
      <button class="btn" onclick={() => vm.backToList()}>
        {t('legend.back')} <kbd>Esc</kbd>
      </button>
    </header>

    <div class="body">
      <div class="left">
        <div class="addrow">
          <LookupField
            bind:this={lookup}
            label={t('invoice.itemLookup')}
            placeholder={t('invoice.itemPlaceholder')}
            search={searchItems}
            onpick={(o) => void pickItem(o)}
            onfull={() => (itemOpen = true)}
          />
          <button class="btn" onclick={() => (itemOpen = true)}>
            {t('invoice.itemSearch')} <kbd>F3</kbd>
          </button>
        </div>

        <ErrorPanel errors={vm.errors} message={vm.error} />

        <div class="gridwrap">
          <LineGrid
            lines={vm.draft.lines}
            meta={vm.meta}
            canSeeCost={false}
            allowDecimals={(l) => vm.meta[l.item_id]?.unit_allows_decimals ?? false}
            onqty={(no, q) => vm.setQty(no, q)}
            onprice={(no, p) => vm.setPrice(no, p)}
            ondiscount={(no, bp, amt) => vm.setDiscount(no, bp, amt)}
            oninsert={() => (itemOpen = true)}
            ondelete={(no) => void vm.removeLine(no)}
            onend={() => lookup?.focus()}
          />
        </div>

        <label class="notes">
          <span class="th">{t('quot.notes')}</span>
          <input
            bind:this={notesEl}
            class="input"
            value={vm.draft.notes}
            aria-label={t('quot.notes')}
            oninput={(e) => void vm.setNotes((e.currentTarget as HTMLInputElement).value)}
          />
        </label>
      </div>

      <aside class="totals">
        <h2 class="th">{t('quot.totals')}</h2>
        <dl>
          <div>
            <dt>{t('quot.gross')}</dt>
            <dd class="num">{formatMoney(vm.totals?.gross ?? 0)}</dd>
          </div>
          <div>
            <dt>{t('quot.discount')}</dt>
            <dd class="num">−{formatMoney(vm.totals?.discount ?? 0)}</dd>
          </div>
        </dl>
        <div class="net">
          <span class="th">{t('quot.netTotal')}</span>
          <span class="big num">{formatMoney(vm.totals?.net_total ?? 0)}</span>
        </div>
        <dl class="counts">
          <div>
            <dt>{t('invoice.items')}</dt>
            <dd class="num">{vm.draft.lines.length}</dd>
          </div>
          <div>
            <dt>{t('invoice.qty')}</dt>
            <dd class="num">{formatQty(vm.draft.lines.reduce((a, l) => a + l.qty, 0))}</dd>
          </div>
        </dl>
        <div class="actions">
          <button class="btn btn-primary" disabled={vm.busy} onclick={() => void save()}>
            {vm.busy ? t('common.wait') : t('quot.save')} <kbd>F5</kbd>
          </button>
        </div>
        <p class="muted note">{t('quot.noStockEffect')}</p>
      </aside>
    </div>
  </section>
{:else if mode === 'view' && vm.viewing}
  {@const row = vm.viewing}
  <section class="view">
    <header>
      <div>
        <h1>
          <span class="mono">{row.number}</span>
          <span class="pill {statusClass(row)}">{t(`quot.status.${row.status}`)}</span>
        </h1>
        <p class="muted">
          {row.customer_name} · {t('quot.validUntil')}
          {formatDate(row.valid_until)}
        </p>
      </div>
      <div class="tools">
        <button class="btn" onclick={() => void vm.edit(row)}>{t('legend.edit')}</button>
        <button class="btn" onclick={() => void print()}>{t('print.print')} <kbd>F8</kbd></button>
        {#if canIssue(row)}
          <button class="btn" disabled={acting} onclick={() => void issue()}>
            {t('quot.issue')} <kbd>Alt+I</kbd>
          </button>
        {/if}
        <button class="btn" disabled={acting} onclick={() => void duplicate()}>
          {t('quot.duplicate')} <kbd>Alt+D</kbd>
        </button>
        {#if canCancel(row)}
          <button class="btn" onclick={startCancel}>{t('quot.cancel')} <kbd>Alt+X</kbd></button>
        {/if}
        <button
          class="btn btn-primary"
          disabled={row.status === 'CONVERTED' || row.status === 'CANCELLED'}
          onclick={() => void convert()}
        >
          {t('quot.convert')} <kbd>F5</kbd>
        </button>
        <button class="btn" onclick={() => vm.backToList()}>
          {t('legend.back')} <kbd>Esc</kbd>
        </button>
      </div>
    </header>

    <ErrorPanel message={vm.error} />

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>{t('quot.item')}</th>
            <th>{t('quot.description')}</th>
            <th class="num">{t('quot.qty')}</th>
            <th class="num">{t('quot.price')}</th>
            <th class="num">{t('quot.amount')}</th>
          </tr>
        </thead>
        <tbody>
          {#each row.lines as line (line.line_no)}
            <tr>
              <td class="mono">{line.line_no}</td>
              <td class="mono">{line.item_code}</td>
              <td>{line.description}</td>
              <td class="num">{formatQty(line.qty)}</td>
              <td class="num mono">{formatMoney(line.unit_price)}</td>
              <td class="num mono">{formatMoney(line.amount)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="totals flat">
      <div>
        <dt>{t('quot.gross')}</dt>
        <dd class="num">{formatMoney(row.gross)}</dd>
      </div>
      <div>
        <dt>{t('quot.discount')}</dt>
        <dd class="num">−{formatMoney(row.discount)}</dd>
      </div>
      <div class="net">
        <dt>{t('quot.netTotal')}</dt>
        <dd class="num big">{formatMoney(row.net_total)}</dd>
      </div>
    </div>

    {#if row.notes}<p class="notes-view">{row.notes}</p>{/if}
    {#if row.status === 'EXPIRED'}
      <p class="muted note">{t('quot.expiredNote')}</p>
    {/if}
  </section>
{:else}
  <p class="muted loading">{t('common.loading')}</p>
{/if}

{#if itemOpen && vm.draft}
  <ItemSearchModal
    onclose={() => (itemOpen = false)}
    onpick={(item: Item, onHand) => {
      itemOpen = false;
      void vm.addItem(item, onHand);
    }}
  />
{/if}

{#if customerOpen && vm.draft}
  <CustomerSearchModal
    onclose={() => (customerOpen = false)}
    onpick={(c: Customer | null) => {
      customerOpen = false;
      void vm.setCustomer(c);
    }}
  />
{/if}

{#if cancelling && vm.viewing}
  <ReasonDialog
    title={t('quot.cancelTitle')}
    intro={t('quot.cancelIntro', { number: vm.viewing.number })}
    submitLabel={t('quot.cancel')}
    onsubmit={cancel}
    onclose={() => (cancelling = false)}
  />
{/if}

{#if printed}
  <TextPrintDialog
    title={printed.number}
    content={printed.content}
    docType="QUOTATION"
    docId={printed.id}
    onclose={() => (printed = null)}
  />
{/if}

<style>
  .list,
  .doc,
  .view {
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
    display: flex;
    align-items: center;
    gap: var(--sp-2);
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
    flex: 1 1 130px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .filters label.grow {
    flex: 2 1 240px;
  }
  .filters .amount {
    flex: 1 1 110px;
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
  .pill.draft {
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .pill.issued {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.converted {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.expired,
  .pill.cancelled {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint,
  .note {
    font-size: var(--fs-xs);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
    padding-bottom: var(--sp-2);
    border-bottom: 1px solid var(--border);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .field.grow {
    flex: 1;
    min-width: 200px;
  }
  .value {
    height: var(--input-h);
    line-height: var(--input-h);
  }
  .lookupbtn {
    justify-content: space-between;
    min-width: 180px;
  }
  .walkin {
    color: var(--text-muted);
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--sp-3);
  }
  .left {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: flex-start;
    min-width: 0;
    min-height: 0;
    gap: var(--sp-2);
  }
  .addrow {
    display: flex;
    gap: var(--sp-2);
  }
  .addrow :global(.lookup) {
    flex: 1;
  }
  .gridwrap {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .gridwrap :global(.grid) {
    flex: 1;
    max-height: 100%;
  }
  .notes {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .totals {
    display: flex;
    flex: none;
    flex-direction: column;
    width: 300px;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .totals.flat {
    width: auto;
    align-self: flex-end;
    min-width: 300px;
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
  }
  dl > div,
  .totals.flat > div {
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
  .net {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--border-strong);
    border-bottom: 1px solid var(--border-strong);
  }
  .big {
    font-size: var(--fs-total);
    font-weight: 650;
  }
  .counts {
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: auto;
  }
  .tools {
    display: flex;
    gap: var(--sp-2);
  }
  .notes-view {
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-2);
    border-radius: var(--radius);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
