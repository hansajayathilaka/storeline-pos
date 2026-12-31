<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { PrintKind } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty, formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { InvoiceViewState } from './invoiceView.state.svelte';
  import { invoiceViewKeys } from './invoiceView.keys';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const invoiceId = Number(params.id ?? 0);
  const view = new InvoiceViewState(
    invoiceId,
    untrack(() => tab.state),
  );

  let voidOpen = $state(false);
  let voidReason = $state('');
  let voidError = $state('');
  let reasonEl: HTMLInputElement | undefined = $state();

  const inv = $derived(view.invoice);
  const canVoid = $derived(
    session.can('sales.invoice.void') &&
      inv !== null &&
      inv.status === 'POSTED' &&
      inv.business_date === session.businessDate,
  );

  onMount(() => void view.load());

  $effect(() =>
    keys.mount(
      'screen',
      invoiceViewKeys({
        reprint: () => void view.reprint(),
        voidInvoice: () => openVoid(),
        salesReturn: () => toasts.show(t('view.returnLater'), 'info'),
        refresh: () => void view.load(),
      }),
    ),
  );

  function openVoid(): void {
    if (!canVoid) {
      toasts.show(t('view.notVoidable'), 'warning');
      return;
    }
    voidReason = '';
    voidError = '';
    voidOpen = true;
  }

  async function submitVoid(): Promise<void> {
    if (voidReason.trim() === '') {
      voidError = t('view.reasonRequired');
      reasonEl?.focus();
      return;
    }
    const error = await view.voidInvoice(voidReason.trim());
    if (error) {
      voidError = error;
      return;
    }
    voidOpen = false;
    toasts.show(t('view.voided'), 'success');
  }

  async function doPrint(kind: PrintKind) {
    await view.reprint(kind);
    if (!view.preview) throw new Error('print failed');
    return view.preview;
  }

  async function doPreview(kind: PrintKind) {
    await view.switchPreview(kind);
    if (!view.preview) throw new Error('preview failed');
    return view.preview;
  }
</script>

<section class="view">
  <header>
    <div class="title">
      <h1 class="mono">{inv?.number ?? t('common.loading')}</h1>
      {#if inv}
        <span class="pill" class:void={inv.status === 'VOID'}>
          {inv.status === 'VOID' ? t('view.statusVoid') : t('view.statusPosted')}
        </span>
      {/if}
      <p class="muted">
        {#if inv}
          {formatDate(inv.business_date)} · {inv.customer_name} · {t('view.postedAt')}
          {formatTimestamp(inv.posted_at)}
        {/if}
      </p>
    </div>
    <div class="actions">
      <button class="btn" onclick={() => void view.reprint()}>
        {t('view.reprint')} <kbd>F8</kbd>
      </button>
      <button class="btn" onclick={() => toasts.show(t('view.returnLater'), 'info')}>
        {t('view.return')} <kbd>Alt+R</kbd>
      </button>
      <button class="btn danger" disabled={!canVoid} onclick={openVoid}>
        {t('view.void')} <kbd>Alt+V</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={view.error} />

  {#if inv?.status === 'VOID'}
    <div class="voidbanner" role="status">
      <strong>{t('view.statusVoid')}</strong>
      {#if inv.void_reason}— {t('view.voidReason')}: {inv.void_reason}{/if}
    </div>
  {/if}

  {#if inv}
    <div class="body">
      <div class="main">
        <div class="meta">
          <div><span class="th">{t('view.customer')}</span><span>{inv.customer_name}</span></div>
          <div><span class="th">{t('view.salesperson')}</span><span>{inv.posted_by}</span></div>
          <!-- With the module off, what an old invoice recorded is still shown. -->
          {#if moduleOn('mechanics') || inv.mechanic_id !== null}
            <div>
              <span class="th">{t('view.mechanic')}</span>
              <span>{inv.mechanic_id === null ? t('invoice.none') : `#${inv.mechanic_id}`}</span>
            </div>
          {/if}
          {#if moduleOn('vehicles') || inv.vehicle_no}
            <div>
              <span class="th">{t('view.vehicle')}</span><span>{inv.vehicle_no || '—'}</span>
            </div>
          {/if}
          <div><span class="th">{t('view.printed')}</span><span>{inv.printed_count}</span></div>
          {#if inv.approved_by}
            <div><span class="th">{t('view.approvedBy')}</span><span>{inv.approved_by}</span></div>
          {/if}
        </div>

        <div class="tablewrap">
          <table>
            <thead>
              <tr>
                <th>{t('view.item')}</th>
                <th>{t('view.description')}</th>
                <th class="num">{t('view.qty')}</th>
                <th class="num">{t('view.price')}</th>
                <th class="num">{t('view.discount')}</th>
                <th class="num">{t('view.amount')}</th>
              </tr>
            </thead>
            <tbody>
              {#each inv.lines as l (l.line_no)}
                <tr>
                  <td class="mono">{l.item_code}</td>
                  <td>{l.description}</td>
                  <td class="num">{formatQty(l.qty)}</td>
                  <td class="num mono">{formatMoney(l.net_unit_price)}</td>
                  <td class="num mono">
                    {l.discount_amount > 0 ? formatMoney(l.discount_amount) : '—'}
                  </td>
                  <td class="num mono">{formatMoney(l.amount)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if inv.notes}<p class="notes">{inv.notes}</p>{/if}
      </div>

      <aside class="side">
        <h2 class="th">{t('view.totals')}</h2>
        <dl>
          <div>
            <dt>{t('view.gross')}</dt>
            <dd class="num">{formatMoney(inv.totals.gross)}</dd>
          </div>
          <div>
            <dt>{t('view.lineDiscounts')}</dt>
            <dd class="num">−{formatMoney(inv.totals.line_discount_total)}</dd>
          </div>
          <div>
            <dt>{t('view.invoiceDiscount')}</dt>
            <dd class="num">−{formatMoney(inv.totals.invoice_discount)}</dd>
          </div>
          <div class="net">
            <dt>{t('view.net')}</dt>
            <dd class="num big">{formatMoney(inv.totals.net_total)}</dd>
          </div>
          <div>
            <dt>{t('view.paid')}</dt>
            <dd class="num">{formatMoney(inv.totals.paid_total)}</dd>
          </div>
          <div>
            <dt>{t('view.onAccount')}</dt>
            <dd class="num">{formatMoney(inv.totals.on_account)}</dd>
          </div>
          <div>
            <dt>{t('view.change')}</dt>
            <dd class="num">{formatMoney(inv.totals.change_given)}</dd>
          </div>
        </dl>

        <h2 class="th">{t('view.tenders')}</h2>
        <ul class="tenders">
          {#each inv.tenders as tender, i (i)}
            <li>
              <span>{t(`tender.${tender.kind}`)}</span>
              <span class="num mono">{formatMoney(tender.amount)}</span>
            </li>
          {:else}
            <li class="muted">{t('invoice.none')}</li>
          {/each}
        </ul>
      </aside>
    </div>
  {:else if view.loading}
    <p class="loading muted">{t('common.loading')}</p>
  {/if}
</section>

{#if voidOpen}
  <Modal
    label={t('view.voidTitle')}
    width={460}
    onbackdrop={() => (voidOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (voidOpen = false), legend: 'legend.cancel' }]}
  >
    <div class="dialog">
      <h2>{t('view.voidTitle')}</h2>
      <p class="muted">{t('view.voidMessage')}</p>
      <label>
        <span class="th">{t('view.reason')}</span>
        <input
          bind:this={reasonEl}
          class="input"
          data-autofocus
          bind:value={voidReason}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void submitVoid();
            }
          }}
        />
      </label>
      <p class="error" role="alert">{voidError}</p>
      <div class="actions">
        <button class="btn" onclick={() => (voidOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" disabled={view.busy} onclick={() => void submitVoid()}>
          {view.busy ? t('common.wait') : t('view.void')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if view.preview}
  <PrintPreview
    preview={view.preview}
    onprint={doPrint}
    onpreview={doPreview}
    onclose={() => (view.preview = null)}
  />
{/if}

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    height: 100%;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }
  .pill {
    align-self: flex-start;
    padding: 0 8px;
    border-radius: 3px;
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
    letter-spacing: 0.06em;
  }
  .pill.void {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .voidbanner {
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--danger);
    border-left-width: 4px;
    border-radius: var(--radius);
    background: var(--danger-bg);
    color: var(--danger);
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--sp-3);
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    gap: var(--sp-2);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .meta > div {
    display: flex;
    flex-direction: column;
    gap: 1px;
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
  .notes {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: var(--fs-small);
    color: var(--text-muted);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    width: 300px;
    flex: none;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow-y: auto;
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
  }
  dl > div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    white-space: nowrap;
  }
  .net {
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--border-strong);
    border-bottom: 1px solid var(--border-strong);
  }
  .net dt {
    white-space: nowrap;
  }
  .big {
    font-size: calc(27px * var(--fs-scale));
    font-weight: 650;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }
  .tenders {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .tenders li {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-5);
  }
  .dialog h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .dialog label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
