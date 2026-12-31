<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type {
    ArEntry,
    ArOpenItem,
    CustomerGroup,
    ReceiptKind,
    ReceiptValidateResult,
    TaxStatus,
  } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { documentText } from '../../lib/print/documentText';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { partyTaxNoToSend, partyTaxProblem } from '../../lib/tax/partyTax';
  import PartyTaxFields from '../../lib/tax/PartyTaxFields.svelte';
  import { taxFields } from '../../lib/tax/taxFields.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { customerCardKeys } from './card.keys';
  import ReasonDialog from '../../lib/components/ReasonDialog.svelte';
  import TextPrintDialog from '../../lib/components/TextPrintDialog.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import CustomerNoteDialog from './CustomerNoteDialog.svelte';
  import { CustomerCardState } from './card.state.svelte';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const customerId = Number(params.id ?? 0);
  const vm = new CustomerCardState(
    customerId,
    untrack(() => tab.state),
  );

  const canReceipt = $derived(session.can('receivables.receipt'));
  const canEdit = $derived(session.can('customers.edit'));
  const canNote = $derived(session.can('receivables.adjust'));
  const card = $derived(vm.card);
  let noteOpen = $state(false);

  let receiptOpen = $state(false);
  let receiptAmount = $state(0);
  let receiptKind = $state<ReceiptKind>('CASH');
  let receiptRef = $state('');
  let receiptPreview = $state.raw<ReceiptValidateResult | null>(null);
  let receiptError = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;

  let editOpen = $state(false);
  let editError = $state('');
  let editName = $state('');
  let editAddress = $state('');
  let editCity = $state('');
  let editMobile = $state('');
  let editPhone = $state('');
  let editGroup = $state<CustomerGroup>('RETAIL');
  let editLimit = $state(0);
  let editDays = $state(0);
  let editHold = $state(false);
  let editTaxStatus = $state<TaxStatus>('UNREGISTERED');
  let editTaxNo = $state('');

  onMount(() => {
    void vm.load();
    void taxFields.load();
  });

  $effect(() =>
    keys.mount(
      'screen',
      customerCardKeys({
        refresh: () => void vm.load(),
        receipt: () => openReceipt(),
        note: () => openNote(),
        edit: () => openEdit(),
      }),
    ),
  );

  const canReverse = $derived(session.can('receivables.receipt.reverse'));
  let reversing = $state(false);
  let printed = $state.raw<{ id: number; number: string; content: string } | null>(null);

  async function printReceipt(id: number, number: string): Promise<void> {
    try {
      printed = { id, number, content: await documentText('RECEIPT', id) };
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    }
  }

  async function reverseReceipt(reason: string): Promise<void> {
    const last = card?.last_receipt;
    if (!last) return;
    await api.direct('receipt_reverse', { receipt_id: last.id, reason });
    reversing = false;
    toasts.show(t('card.receiptReversed', { number: last.number }), 'success');
    void vm.load();
  }

  async function deactivate(): Promise<void> {
    const c = card?.customer;
    if (!c) return;
    const yes = await ui.confirm(
      t('card.deactivateTitle'),
      t('card.deactivateMessage', { name: c.name }),
      false,
    );
    if (!yes) return;
    try {
      await api.direct('customers_deactivate', { id: c.id });
      editOpen = false;
      toasts.show(t('card.deactivated', { name: c.name }), 'success');
      void vm.load();
    } catch (e) {
      editError = isApiError(e) ? e.message : t('form.failed');
    }
  }

  function openReceipt(): void {
    if (!canReceipt) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    receiptAmount = card ? Math.max(0, card.open_total) : 0;
    receiptKind = 'CASH';
    receiptRef = '';
    receiptPreview = null;
    receiptError = '';
    receiptOpen = true;
    schedulePreview();
  }

  function openNote(): void {
    if (!canNote) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    noteOpen = true;
  }

  function notePosted(number: string): void {
    noteOpen = false;
    toasts.show(t('note.saved', { number }), 'success');
    void vm.load();
  }

  function schedulePreview(): void {
    clearTimeout(timer);
    timer = setTimeout(() => void previewReceipt(), 180);
  }

  async function previewReceipt(): Promise<void> {
    if (receiptAmount <= 0) {
      receiptPreview = null;
      return;
    }
    receiptPreview = await vm.validateReceipt(receiptAmount);
  }

  async function postReceipt(): Promise<void> {
    if (!inputsReady()) return;
    if (receiptAmount <= 0) {
      receiptError = t('card.receiptAmountRequired');
      return;
    }
    receiptError = '';
    const outcome = await vm.postReceipt(receiptAmount, receiptKind, receiptRef);
    if (!outcome.ok) {
      receiptError = outcome.error;
      return;
    }
    receiptOpen = false;
    toasts.show(t('card.receiptSaved', { number: outcome.result.receipt.number }), 'success');
  }

  function openEdit(): void {
    if (!canEdit) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    const c = card?.customer;
    if (!c) return;
    editName = c.name;
    editAddress = c.address1;
    editCity = c.city;
    editMobile = c.mobile;
    editPhone = c.phone;
    editGroup = c.group;
    editLimit = c.credit_limit;
    editDays = c.credit_days;
    editHold = c.on_hold;
    editTaxStatus = c.tax_status;
    editTaxNo = c.tax_no;
    editError = '';
    editOpen = true;
  }

  async function saveEdit(): Promise<void> {
    if (!inputsReady()) return;
    if (editName.trim() === '') {
      editError = t('customer.createNameRequired');
      return;
    }
    // F17-FR-004: only checked and sent while tax is on (F17-FR-001).
    const taxProblem = taxFields.enabled ? partyTaxProblem(editTaxStatus, editTaxNo) : null;
    if (taxProblem) {
      editError = t(taxProblem);
      return;
    }
    const error = await vm.update({
      id: customerId,
      name: editName.trim(),
      address1: editAddress.trim(),
      city: editCity.trim(),
      mobile: editMobile.trim(),
      phone: editPhone.trim(),
      group: editGroup,
      credit_limit: editLimit,
      credit_days: editDays,
      on_hold: editHold,
      ...(taxFields.enabled
        ? { tax_status: editTaxStatus, tax_no: partyTaxNoToSend(editTaxStatus, editTaxNo) }
        : {}),
      row_version: card?.customer.row_version,
    });
    if (error) {
      editError = error;
      return;
    }
    editOpen = false;
    toasts.show(t('card.editSaved'), 'success');
  }

  async function openInvoice(id: number | null, number: string): Promise<void> {
    if (id === null) return;
    await openScreen('sales.invoice.view', { id }, number);
  }

  function openItemRow(item: ArOpenItem): void {
    if (item.doc_type === 'INVOICE') void openInvoice(item.doc_id, item.doc_no);
  }

  function ledgerRow(entry: ArEntry): void {
    if (entry.doc_type === 'INVOICE' || entry.doc_type === 'INVOICE_VOID') {
      void openInvoice(entry.doc_id, entry.doc_no);
    }
  }
</script>

<section class="card">
  <header>
    <div>
      <h1>
        {#if card}{card.customer.code} · {card.customer.name}{:else}{t('common.loading')}{/if}
      </h1>
      <p class="muted">
        {#if card}
          {t(`group.${card.customer.group}`)} · {card.customer.city}
          {#if card.customer.on_hold}<span class="pill hold">{t('card.onHold')}</span>{/if}
          {#if taxFields.enabled}
            · {t(
              `tax.status.${card.customer.tax_status}`,
            )}{#if card.customer.tax_status === 'REGISTERED'}
              <span class="mono">{card.customer.tax_no}</span>{/if}
          {/if}
        {/if}
      </p>
    </div>
    <div class="actions">
      {#if canReceipt}
        <button class="btn btn-primary" onclick={openReceipt}>
          {t('card.receipt')} <kbd>Alt+R</kbd>
        </button>
      {/if}
      {#if canNote}
        <button class="btn" onclick={openNote}>{t('note.open')} <kbd>Alt+N</kbd></button>
      {/if}
      {#if canEdit}
        <button class="btn" onclick={openEdit}>{t('card.edit')} <kbd>Alt+E</kbd></button>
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
        <span class="th">{t('card.balance')}</span><span
          class="num big"
          class:neg={card.customer.balance > 0}
        >
          {formatMoney(card.customer.balance)}
        </span>
      </div>
      <div>
        <span class="th">{t('card.creditLimit')}</span><span class="num">
          {formatMoney(card.customer.credit_limit)}
        </span>
      </div>
      <div>
        <span class="th">{t('card.available')}</span><span class="num">
          {formatMoney(card.credit_available)}
        </span>
      </div>
      <div>
        <span class="th">{t('card.overdue')}</span><span
          class="num"
          class:neg={card.customer.overdue > 0}
        >
          {formatMoney(card.customer.overdue)}
        </span>
      </div>
      <div>
        <span class="th">{t('card.creditDays')}</span><span class="num">
          {card.customer.credit_days}
        </span>
      </div>
      <div>
        <span class="th">{t('card.mobile')}</span><span class="mono">
          {card.customer.mobile || '—'}
        </span>
      </div>
      <div>
        <span class="th">{t('card.lastInvoice')}</span><span class="mono">
          {card.last_invoice?.number ?? t('card.none')}
        </span>
      </div>
      <div>
        <span class="th">{t('card.lastReceipt')}</span><span class="mono">
          {card.last_receipt?.number ?? t('card.none')}
        </span>
        {#if card.last_receipt}
          {@const last = card.last_receipt}
          <span class="mini">
            {#if canReceipt}
              <button class="btn" onclick={() => void printReceipt(last.id, last.number)}>
                {t('print.print')}
              </button>
            {/if}
            {#if canReverse}
              <button class="btn" onclick={() => (reversing = true)}>{t('form.reverse')}</button>
            {/if}
          </span>
        {/if}
      </div>
    </div>

    <div class="panels">
      <div class="panel">
        <h2 class="th">{t('card.openItems')}</h2>
        <div class="tablewrap">
          <table>
            <thead>
              <tr>
                <th>{t('card.docNo')}</th>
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
                  class:linked={item.doc_type === 'INVOICE'}
                  tabindex={item.doc_type === 'INVOICE' ? 0 : -1}
                  onclick={() => openItemRow(item)}
                  onkeydown={(e) => {
                    if (e.key === 'Enter' && item.doc_type === 'INVOICE') {
                      e.preventDefault();
                      openItemRow(item);
                    }
                  }}
                >
                  <td class="mono">{item.doc_no}</td>
                  <td class="mono">{formatDate(item.doc_date)}</td>
                  <td class="mono">{formatDate(item.due_date)}</td>
                  <td class="num mono">{formatMoney(item.original_amount)}</td>
                  <td class="num mono">{formatMoney(item.open_amount)}</td>
                  <td class="num">{item.overdue_days}</td>
                </tr>
              {:else}
                <tr><td colspan="6" class="empty">{t('card.noOpenItems')}</td></tr>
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
                  class:linked={entry.doc_type === 'INVOICE' || entry.doc_type === 'INVOICE_VOID'}
                  tabindex={entry.doc_type === 'INVOICE' || entry.doc_type === 'INVOICE_VOID'
                    ? 0
                    : -1}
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
      <div class="panel">
        <h2 class="th">{t('card.chequesHeld')}</h2>
        {#if card.cheques_held.length === 0}
          <p class="muted">{t('card.noCheques')}</p>
        {:else}
          <div class="tablewrap">
            <table>
              <thead>
                <tr>
                  <th>{t('card.chequeNo')}</th>
                  <th>{t('card.bank')}</th>
                  <th>{t('card.chequeDate')}</th>
                  <th>{t('card.status')}</th>
                  <th class="num">{t('card.amount')}</th>
                </tr>
              </thead>
              <tbody>
                {#each card.cheques_held as c (c.id)}
                  <tr>
                    <td class="mono">{c.cheque_no}</td>
                    <td>{c.bank_name}</td>
                    <td>{formatDate(c.cheque_date)}</td>
                    <td>{t(`cheques.status.${c.status}`)}</td>
                    <td class="num">{formatMoney(c.amount)}</td>
                  </tr>
                {/each}
              </tbody>
              <tfoot>
                <tr>
                  <th colspan="4">{t('card.total')}</th>
                  <th class="num">{formatMoney(card.cheques_held_total)}</th>
                </tr>
              </tfoot>
            </table>
          </div>
        {/if}
      </div>
      <div class="panel">
        <h2 class="th">{t('card.itemsBought')}</h2>
        {#if card.items_bought.length === 0}
          <p class="muted">{t('card.noItems')}</p>
        {:else}
          <div class="tablewrap">
            <table>
              <thead>
                <tr>
                  <th>{t('card.itemCode')}</th>
                  <th>{t('card.description')}</th>
                  <th class="num">{t('card.qty')}</th>
                  <th class="num">{t('card.lastPrice')}</th>
                  <th>{t('card.lastDate')}</th>
                  <th class="num">{t('card.times')}</th>
                </tr>
              </thead>
              <tbody>
                {#each card.items_bought as item (item.item_id)}
                  <tr>
                    <td class="mono">{item.code}</td>
                    <td>{item.description}</td>
                    <td class="num">{(item.qty / 1000).toFixed(3)}</td>
                    <td class="num">{formatMoney(item.last_unit_price)}</td>
                    <td>{formatDate(item.last_date)}</td>
                    <td class="num">{item.times}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>
    </div>
  {:else if vm.loading}
    <p class="muted">{t('common.loading')}</p>
  {/if}
</section>

{#if reversing && card?.last_receipt}
  <ReasonDialog
    title={t('card.reverseTitle')}
    intro={t('card.reverseIntro', {
      number: card.last_receipt.number,
      total: formatMoney(card.last_receipt.total),
    })}
    onsubmit={reverseReceipt}
    onclose={() => (reversing = false)}
  />
{/if}

{#if printed}
  <TextPrintDialog
    title={printed.number}
    content={printed.content}
    docType="RECEIPT"
    docId={printed.id}
    onclose={() => (printed = null)}
  />
{/if}

{#if noteOpen && card}
  <CustomerNoteDialog
    {customerId}
    openItems={card.open_items}
    onclose={() => (noteOpen = false)}
    onposted={(note) => notePosted(note.number)}
  />
{/if}

{#if receiptOpen}
  <Modal
    label={t('card.receiptTitle')}
    width={560}
    onbackdrop={() => (receiptOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (receiptOpen = false), legend: 'legend.cancel' }]}
  >
    <div class="dialog">
      <h2>{t('card.receiptTitle')}</h2>
      <div class="row">
        <label>
          <span class="th">{t('card.receiptAmount')}</span>
          <MoneyInput
            label={t('card.receiptAmount')}
            value={receiptAmount}
            autofocus
            onchange={(v) => {
              receiptAmount = v;
              schedulePreview();
            }}
            onenter={() => void postReceipt()}
          />
        </label>
        <label>
          <span class="th">{t('card.receiptKind')}</span>
          <select class="input" bind:value={receiptKind} aria-label={t('card.receiptKind')}>
            <option value="CASH">{t('tender.CASH')}</option>
            <option value="CHEQUE">{t('tender.CHEQUE')}</option>
            <option value="CARD">{t('tender.CARD')}</option>
          </select>
        </label>
        <label>
          <span class="th">{t('card.receiptReference')}</span>
          <input class="input mono" bind:value={receiptRef} />
        </label>
      </div>

      {#if receiptPreview}
        <div class="preview">
          <h3 class="th">{t('card.receiptPreview')}</h3>
          <table>
            <thead>
              <tr>
                <th>{t('card.docNo')}</th>
                <th class="num">{t('card.open')}</th>
                <th class="num">{t('card.receiptAllocations')}</th>
              </tr>
            </thead>
            <tbody>
              {#each receiptPreview.allocations as a (a.open_item_id)}
                <tr>
                  <td class="mono">{a.doc_no}</td>
                  <td class="num mono">{formatMoney(a.open_amount)}</td>
                  <td class="num mono">{formatMoney(a.proposed)}</td>
                </tr>
              {:else}
                <tr><td colspan="3" class="empty">{t('card.noOpenItems')}</td></tr>
              {/each}
            </tbody>
          </table>
          {#if receiptPreview.advance_amount > 0}
            <p class="advance">
              {t('card.receiptAdvance')}:
              <b class="num">{formatMoney(receiptPreview.advance_amount)}</b>
            </p>
          {/if}
        </div>
      {/if}

      <p class="error" role="alert">{receiptError}</p>
      <div class="actions">
        <button class="btn" onclick={() => (receiptOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void postReceipt()}>
          {vm.busy ? t('common.wait') : t('card.receiptApply')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if editOpen}
  <Modal
    label={t('card.editTitle')}
    width={640}
    onbackdrop={() => (editOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (editOpen = false), legend: 'legend.cancel' }]}
  >
    <div class="dialog">
      <h2>{t('card.editTitle')}</h2>
      <div class="grid">
        <label class="span2">
          <span class="th">{t('card.name')}</span>
          <input class="input" bind:value={editName} data-autofocus />
        </label>
        <label>
          <span class="th">{t('card.city')}</span>
          <input class="input" bind:value={editCity} />
        </label>
        <label>
          <span class="th">{t('card.address')}</span>
          <input class="input" bind:value={editAddress} />
        </label>
        <label>
          <span class="th">{t('card.mobile')}</span>
          <input class="input mono" bind:value={editMobile} />
        </label>
        <label>
          <span class="th">{t('card.phone')}</span>
          <input class="input mono" bind:value={editPhone} />
        </label>
        <label>
          <span class="th">{t('card.group')}</span>
          <select class="input" bind:value={editGroup} aria-label={t('card.group')}>
            <option value="RETAIL">{t('group.RETAIL')}</option>
            {#if moduleOn('mechanics') || card?.customer.group === 'MECHANIC'}<option
                value="MECHANIC"
              >
                {t('group.MECHANIC')}
              </option>{/if}
            <option value="TRADE">{t('group.TRADE')}</option>
            <option value="OTHER">{t('group.OTHER')}</option>
          </select>
        </label>
        <label>
          <span class="th">{t('card.creditLimit')}</span>
          <MoneyInput
            label={t('card.creditLimit')}
            value={editLimit}
            onchange={(v) => (editLimit = v)}
          />
        </label>
        <label>
          <span class="th">{t('card.creditDays')}</span>
          <input class="input num" type="number" min="0" bind:value={editDays} />
        </label>
        {#if taxFields.enabled}
          <PartyTaxFields bind:status={editTaxStatus} bind:taxNo={editTaxNo} />
        {/if}
        <label class="check">
          <input type="checkbox" bind:checked={editHold} />
          <span>{t('card.onHold')}</span>
        </label>
      </div>
      <p class="error" role="alert">{editError}</p>
      <div class="actions">
        {#if card?.customer.is_active}
          <button class="btn" onclick={() => void deactivate()}>{t('card.deactivate')}</button>
        {/if}
        <button class="btn" onclick={() => (editOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void saveEdit()}>
          {vm.busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
        </button>
      </div>
    </div>
  </Modal>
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
    min-width: 0;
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
  .summary {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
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
  .neg {
    color: var(--danger);
  }
  .pill.hold {
    margin-left: var(--sp-2);
    padding: 0 6px;
    border-radius: 3px;
    background: var(--warning-bg);
    color: var(--warning);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
  }
  .panels {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    gap: var(--sp-3);
    flex: 1;
    min-height: 0;
    min-width: 0;
  }
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    gap: var(--sp-1);
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
    max-width: 100%;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .panel table {
    min-width: 540px;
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
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  .dialog h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: var(--sp-3);
  }
  .row label,
  .grid label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .check {
    flex-direction: row !important;
    align-items: center;
    gap: var(--sp-2) !important;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .advance {
    font-size: var(--fs-small);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
