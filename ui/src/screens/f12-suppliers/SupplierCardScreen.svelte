<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { ApEntry, ApOpenItem } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { documentText } from '../../lib/print/documentText';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { taxFields } from '../../lib/tax/taxFields.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { supplierCardKeys } from './card.keys';
  import ReasonDialog from '../../lib/components/ReasonDialog.svelte';
  import TextPrintDialog from '../../lib/components/TextPrintDialog.svelte';
  import SupplierBillDialog from './SupplierBillDialog.svelte';
  import SupplierDialog from './SupplierDialog.svelte';
  import SupplierPaymentDialog from './SupplierPaymentDialog.svelte';
  import SupplierNoteDialog from './SupplierNoteDialog.svelte';
  import SupplierTaxDialog from './SupplierTaxDialog.svelte';
  import { SupplierCardState } from './card.state.svelte';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const supplierId = Number(params.id ?? 0);
  const vm = new SupplierCardState(supplierId);
  const card = $derived(vm.card);
  const canNote = $derived(session.can('payables.adjust'));
  let noteOpen = $state(false);
  const canTax = $derived(session.can('suppliers.edit'));
  let taxOpen = $state(false);
  const canPay = $derived(session.can('payables.payment'));
  let dialog = $state<'edit' | 'pay' | 'bill' | 'reverse' | null>(null);
  let printed = $state.raw<{ id: number; number: string; content: string } | null>(null);

  onMount(() => {
    void vm.load();
    void taxFields.load();
  });

  $effect(() =>
    keys.mount(
      'screen',
      supplierCardKeys({
        refresh: () => void vm.load(),
        edit: () => openDialog('edit', canTax),
        pay: () => openDialog('pay', canPay),
        bill: () => openDialog('bill', canNote),
        note: () => openNote(),
        taxStatus: () => openTax(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
      }),
    ),
  );

  function openDialog(which: 'edit' | 'pay' | 'bill' | 'reverse', allowed: boolean): void {
    if (!card) return;
    if (!allowed) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    dialog = which;
  }

  function done(message: string): void {
    dialog = null;
    toasts.show(message, 'success');
    void vm.load();
  }

  async function printPayment(id: number, number: string): Promise<void> {
    try {
      printed = { id, number, content: await documentText('SUPPLIER_PAYMENT', id) };
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    }
  }

  async function reversePayment(reason: string): Promise<void> {
    const last = card?.last_payment;
    if (!last) return;
    await api.direct('supplier_payment_reverse', { payment_id: last.id, reason });
    done(t('sup.pay.reversed', { number: last.number }));
  }

  function openNote(): void {
    if (!canNote) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    noteOpen = true;
  }

  function openTax(): void {
    if (!canTax) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    if (!taxFields.enabled) {
      toasts.show(t('tax.party.taxOff'), 'info');
      return;
    }
    taxOpen = true;
  }

  function taxSaved(): void {
    taxOpen = false;
    toasts.show(t('tax.party.saved'), 'success');
    void vm.load();
  }

  function notePosted(number: string): void {
    noteOpen = false;
    toasts.show(t('sup.note.saved', { number }), 'success');
    void vm.load();
  }

  async function openGrn(id: number | null, number: string): Promise<void> {
    if (id === null) return;
    const grn = await api.grn.get({ id }).catch(() => null);
    if (!grn) {
      toasts.show(t('grnDoc.notFound'), 'warning');
      return;
    }
    await openScreen('grn.new', { id }, number);
  }

  function openItemRow(item: ApOpenItem): void {
    if (item.doc_type === 'GRN' && item.doc_id !== null) void openGrn(item.doc_id, item.doc_no);
  }

  function ledgerRow(entry: ApEntry): void {
    if (entry.doc_type === 'GRN' && entry.doc_id !== null) void openGrn(entry.doc_id, entry.doc_no);
  }
</script>

<section class="card">
  <header>
    <div>
      <h1>{card ? `${card.supplier.code} · ${card.supplier.name}` : t('common.loading')}</h1>
      <p class="muted">
        {#if card}
          {card.supplier.city} · {t('sup.terms')}
          {card.supplier.terms_days}
          {t('sup.days')} · <span class="mono">{card.supplier.mobile}</span>
          {#if taxFields.enabled}
            · {t(
              `tax.status.${card.supplier.tax_status}`,
            )}{#if card.supplier.tax_status === 'REGISTERED'}
              <span class="mono">{card.supplier.tax_no}</span>{/if}
          {/if}
        {/if}
      </p>
    </div>
    <div class="actions">
      {#if canPay}
        <button class="btn btn-primary" onclick={() => openDialog('pay', canPay)}>
          {t('sup.pay.open')} <kbd>Alt+P</kbd>
        </button>
      {/if}
      {#if canNote}
        <button class="btn" onclick={() => openDialog('bill', canNote)}>
          {t('sup.bill.open')} <kbd>Alt+B</kbd>
        </button>
      {/if}
      {#if canTax}
        <button class="btn" onclick={() => openDialog('edit', canTax)}>
          {t('sup.form.edit')} <kbd>Alt+E</kbd>
        </button>
      {/if}
      {#if canTax && taxFields.enabled}
        <button class="btn" onclick={openTax}>{t('tax.party.open')} <kbd>Alt+T</kbd></button>
      {/if}
      {#if canNote}
        <button class="btn" onclick={openNote}>{t('sup.note.open')} <kbd>Alt+N</kbd></button>
      {/if}
      <button class="btn" onclick={() => void vm.load()}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={vm.error} />

  {#if card}
    <div class="summary">
      <div>
        <span class="th">{t('sup.balance')}</span>
        <span class="num big" class:owed={card.supplier.balance > 0}>
          {formatMoney(card.supplier.balance)}
        </span>
      </div>
      <div>
        <span class="th">{t('sup.openTotal')}</span>
        <span class="num">{formatMoney(card.open_total)}</span>
      </div>
      <div>
        <span class="th">{t('sup.overdueTotal')}</span>
        <span class="num" class:neg={card.overdue_total > 0}>
          {formatMoney(card.overdue_total)}
        </span>
      </div>
      <div>
        <span class="th">{t('sup.lastGrn')}</span>
        <span class="mono">{card.last_grn?.number ?? t('card.none')}</span>
      </div>
      <div>
        <span class="th">{t('sup.lastPayment')}</span>
        <span class="mono">{card.last_payment?.number ?? t('card.none')}</span>
        {#if card.last_payment}
          {@const last = card.last_payment}
          <span class="mini">
            {#if canPay || canNote}
              <button class="btn" onclick={() => void printPayment(last.id, last.number)}>
                {t('print.print')}
              </button>
            {/if}
            {#if canNote}
              <button class="btn" onclick={() => openDialog('reverse', canNote)}>
                {t('form.reverse')}
              </button>
            {/if}
          </span>
        {/if}
      </div>
      <div>
        <span class="th">{t('sup.itemsSupplied')}</span>
        <span class="num">{card.items_supplied.length}</span>
      </div>
    </div>

    <div class="panels">
      <div class="panel">
        <h2 class="th">{t('sup.openInvoices')}</h2>
        <div class="tablewrap">
          <table>
            <thead>
              <tr>
                <th>{t('card.docNo')}</th>
                <th>{t('grnDoc.invoiceNo')}</th>
                <th>{t('card.date')}</th>
                <th>{t('card.dueDate')}</th>
                <th class="num">{t('card.original')}</th>
                <th class="num">{t('card.open')}</th>
                <th class="num">{t('card.age')}</th>
              </tr>
            </thead>
            <tbody>
              {#each card.open_items as item, i (item.id)}
                <tr
                  data-row={i}
                  class:linked={item.doc_type === 'GRN'}
                  tabindex={item.doc_type === 'GRN' ? 0 : -1}
                  onclick={() => openItemRow(item)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter' && item.doc_type === 'GRN') {
                      e.preventDefault();
                      openItemRow(item);
                    }
                  }}
                >
                  <td class="mono">{item.doc_no}</td>
                  <td class="mono">{item.supplier_invoice_no || '—'}</td>
                  <td class="mono">{formatDate(item.doc_date)}</td>
                  <td class="mono">{formatDate(item.due_date)}</td>
                  <td class="num mono">{formatMoney(item.original_amount)}</td>
                  <td class="num mono">{formatMoney(item.open_amount)}</td>
                  <td class="num">{item.overdue_days}</td>
                </tr>
              {:else}
                <tr><td colspan="7" class="empty">{t('card.noOpenItems')}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

      <div class="panel">
        <h2 class="th">{t('card.ledger')}</h2>
        <div class="tablewrap">
          <table>
            <thead>
              <tr>
                <th>{t('card.date')}</th>
                <th>{t('card.docNo')}</th>
                <th>{t('card.description')}</th>
                <th class="num">{t('card.debit')}</th>
                <th class="num">{t('card.creditCol')}</th>
                <th class="num">{t('card.running')}</th>
              </tr>
            </thead>
            <tbody>
              {#each card.ledger as entry, i (entry.id)}
                <tr
                  data-row={i}
                  class:linked={entry.doc_type === 'GRN'}
                  tabindex={entry.doc_type === 'GRN' ? 0 : -1}
                  onclick={() => ledgerRow(entry)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      ledgerRow(entry);
                    }
                  }}
                >
                  <td class="mono">{formatDate(entry.business_date)}</td>
                  <td class="mono">{entry.doc_no}</td>
                  <td>{entry.description}</td>
                  <td class="num mono">{entry.debit > 0 ? formatMoney(entry.debit) : '—'}</td>
                  <td class="num mono">{entry.credit > 0 ? formatMoney(entry.credit) : '—'}</td>
                  <td class="num mono">{formatMoney(entry.running_balance)}</td>
                </tr>
              {:else}
                <tr><td colspan="6" class="empty">{t('card.noLedger')}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    </div>

    {#if card.items_supplied.length > 0}
      <div class="supplied">
        <h2 class="th">{t('sup.itemsSupplied')}</h2>
        <div class="chips">
          {#each card.items_supplied as item (item.item_id)}
            <span class="chip"><span class="mono">{item.code}</span> {item.description}</span>
          {/each}
        </div>
      </div>
    {/if}
  {:else if vm.loading}
    <p class="muted">{t('common.loading')}</p>
  {/if}
</section>

{#if noteOpen && card}
  <SupplierNoteDialog
    {supplierId}
    openItems={card.open_items}
    onclose={() => (noteOpen = false)}
    onposted={(note) => notePosted(note.number)}
  />
{/if}

{#if card && dialog === 'edit'}
  <SupplierDialog
    supplier={card.supplier}
    onclose={() => (dialog = null)}
    onsaved={(s) => done(t('sup.form.saved', { name: s.name }))}
  />
{:else if card && dialog === 'pay'}
  <SupplierPaymentDialog
    {supplierId}
    owed={card.supplier.balance}
    onclose={() => (dialog = null)}
    onposted={(p) => {
      done(t('sup.pay.saved', { number: p.number }));
      void printPayment(p.id, p.number);
    }}
  />
{:else if card && dialog === 'bill'}
  <SupplierBillDialog
    {supplierId}
    onclose={() => (dialog = null)}
    onposted={(b) => done(t('sup.bill.saved', { number: b.number }))}
  />
{:else if card?.last_payment && dialog === 'reverse'}
  <ReasonDialog
    title={t('sup.pay.reverseTitle')}
    intro={t('sup.pay.reverseIntro', {
      number: card.last_payment.number,
      total: formatMoney(card.last_payment.total),
    })}
    onsubmit={reversePayment}
    onclose={() => (dialog = null)}
  />
{/if}

{#if printed}
  <TextPrintDialog
    title={printed.number}
    content={printed.content}
    docType="SUPPLIER_PAYMENT"
    docId={printed.id}
    onclose={() => (printed = null)}
  />
{/if}

{#if taxOpen && card}
  <SupplierTaxDialog
    supplier={card.supplier}
    onclose={() => (taxOpen = false)}
    onsaved={() => taxSaved()}
  />
{/if}

<style>
  .mini {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }
  .card {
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
  .summary {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: var(--sp-2) var(--sp-4);
    padding: var(--sp-3);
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
  .owed {
    color: var(--text);
  }
  .neg {
    color: var(--danger);
  }
  .panels {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
    flex: 1;
    min-height: 0;
  }
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    gap: var(--sp-1);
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
    padding: 0 var(--sp-2);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
    font-size: var(--fs-small);
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  tr.linked {
    cursor: pointer;
  }
  tr.linked:hover {
    background: var(--surface-2);
  }
  .empty {
    height: 60px;
    text-align: center;
    color: var(--text-muted);
  }
  .supplied {
    max-height: 120px;
    overflow: auto;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .chip {
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--surface-2);
    font-size: var(--fs-xs);
  }
</style>
