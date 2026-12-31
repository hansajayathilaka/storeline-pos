<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { SalesInvoice, Tender } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import WarningBanner from '../../lib/components/WarningBanner.svelte';
  import type { InvoiceState } from './invoice.state.svelte';

  interface Props {
    invoice: InvoiceState;
    onclose: () => void;
    onposted: (invoice: SalesInvoice, invoiceState: InvoiceState) => void;
    onapproval: () => void;
  }
  let { invoice, onclose, onposted, onapproval }: Props = $props();

  let busy = $state(false);
  /** The last post was refused: say so, since the dialog otherwise looks the same as before. */
  let notSaved = $state(false);
  let postButton: HTMLButtonElement | undefined = $state();

  onMount(() => {
    void invoice.openPayment();
    return () => void invoice.closePayment();
  });

  const draft = $derived(invoice.draft);
  const totals = $derived(invoice.totals);
  const tenders = $derived<readonly Tender[]>(draft?.tenders ?? []);
  const net = $derived(totals?.net_total ?? 0);
  const change = $derived(totals?.change_given ?? 0);
  const onAccount = $derived(totals?.on_account ?? 0);
  const pending = $derived(invoice.pendingWarnings);

  async function add(kind: Tender['kind']): Promise<void> {
    await invoice.addTender(kind);
  }

  function amountOf(t: Tender): number {
    return t.amount;
  }

  async function post(): Promise<void> {
    if (busy || !inputsReady()) return;
    busy = true;
    notSaved = false;
    const res = await invoice.post();
    busy = false;
    if (res.ok) {
      onposted(res.invoice, invoice);
      return;
    }
    notSaved = true;
    if (res.reason === 'approval') onapproval();
    else if (res.reason === 'warnings') {
      // Enter now accepts the warnings and posts.
      await tick();
      postButton?.focus();
    }
  }

  async function acknowledge(): Promise<void> {
    if (!inputsReady()) return;
    invoice.acknowledge();
    await post();
  }
</script>

<Modal
  label={t('payment.title')}
  width={640}
  onbackdrop={onclose}
  bindings={[
    { keys: 'f5', handler: () => void post(), legend: 'legend.post' },
    { keys: 'ctrl+enter', handler: () => void acknowledge(), legend: 'legend.acknowledge' },
    { keys: 'escape', handler: onclose, legend: 'legend.back' },
    { keys: 'alt+1', handler: () => void add('CASH'), legend: 'legend.addCash' },
    { keys: 'alt+2', handler: () => void add('CHEQUE'), legend: 'legend.addCheque' },
    { keys: 'alt+3', handler: () => void add('CARD'), legend: 'legend.addCard' },
    { keys: 'alt+4', handler: () => void add('ON_ACCOUNT'), legend: 'legend.addOnAccount' },
  ]}
>
  <div class="panel">
    <header>
      <div>
        <h2>{t('payment.title')}</h2>
        <p class="muted">
          {draft?.customer_name ?? t('payment.walkIn')} · {t('payment.invoiceNew')}
        </p>
      </div>
      <div class="due">
        <span class="th">{t('payment.amountDue')}</span>
        <span class="big num">{formatMoney(net)}</span>
      </div>
    </header>

    <div class="quick">
      <button class="btn" onclick={() => void add('CASH')}>
        {t('payment.cash')} <kbd>Alt+1</kbd>
      </button>
      <button class="btn" onclick={() => void add('CHEQUE')}>
        {t('payment.cheque')} <kbd>Alt+2</kbd>
      </button>
      <button class="btn" onclick={() => void add('CARD')}>
        {t('payment.card')} <kbd>Alt+3</kbd>
      </button>
      <button class="btn" onclick={() => void add('ON_ACCOUNT')}>
        {t('payment.onAccount')} <kbd>Alt+4</kbd>
      </button>
    </div>

    <div class="tenders">
      <table>
        <thead>
          <tr>
            <th>{t('payment.kind')}</th>
            <th class="num">{t('payment.amount')}</th>
            <th>{t('payment.reference')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each tenders as tender, i (i)}
            <tr>
              <td class="kind">{t(`tender.${tender.kind}`)}</td>
              <td class="num amt">
                <MoneyInput
                  label={t('payment.amountFor', { kind: t(`tender.${tender.kind}`) })}
                  value={amountOf(tender)}
                  autofocus={i === 0}
                  onchange={(v) => void invoice.updateTender(i, { amount: v })}
                />
              </td>
              <td>
                {#if tender.kind === 'CHEQUE'}
                  <div class="cheque">
                    <input
                      class="input"
                      aria-label={t('payment.bank')}
                      placeholder={t('payment.bank')}
                      value={tender.cheque?.bank ?? tender.reference ?? ''}
                      oninput={(e) =>
                        void invoice.updateTender(i, {
                          reference: (e.currentTarget as HTMLInputElement).value,
                          cheque: {
                            bank: (e.currentTarget as HTMLInputElement).value,
                            branch: tender.cheque?.branch ?? '',
                            cheque_no: tender.cheque?.cheque_no ?? '',
                            cheque_date: tender.cheque?.cheque_date ?? draft?.business_date ?? '',
                          },
                        })}
                    />
                    <input
                      class="input"
                      aria-label={t('payment.branch')}
                      placeholder={t('payment.branch')}
                      value={tender.cheque?.branch ?? ''}
                      oninput={(e) =>
                        void invoice.updateTender(i, {
                          cheque: {
                            bank: tender.cheque?.bank ?? tender.reference ?? '',
                            branch: (e.currentTarget as HTMLInputElement).value,
                            cheque_no: tender.cheque?.cheque_no ?? '',
                            cheque_date: tender.cheque?.cheque_date ?? draft?.business_date ?? '',
                          },
                        })}
                    />
                    <input
                      class="input mono"
                      aria-label={t('payment.chequeNo')}
                      placeholder={t('payment.chequeNo')}
                      value={tender.cheque?.cheque_no ?? ''}
                      oninput={(e) =>
                        void invoice.updateTender(i, {
                          cheque: {
                            bank: tender.cheque?.bank ?? '',
                            branch: tender.cheque?.branch ?? '',
                            cheque_no: (e.currentTarget as HTMLInputElement).value,
                            cheque_date: tender.cheque?.cheque_date ?? draft?.business_date ?? '',
                          },
                        })}
                    />
                    <DateInput
                      label={t('payment.chequeDate')}
                      value={tender.cheque?.cheque_date ?? draft?.business_date ?? ''}
                      businessDate={draft?.business_date ?? ''}
                      allowFuture
                      onchange={(v) =>
                        void invoice.updateTender(i, {
                          cheque: {
                            bank: tender.cheque?.bank ?? '',
                            branch: tender.cheque?.branch ?? '',
                            cheque_no: tender.cheque?.cheque_no ?? '',
                            cheque_date: v,
                          },
                        })}
                    />
                  </div>
                {:else if tender.kind === 'CARD'}
                  <input
                    class="input mono"
                    aria-label={t('payment.reference')}
                    value={tender.reference ?? ''}
                    oninput={(e) =>
                      void invoice.updateTender(i, {
                        reference: (e.currentTarget as HTMLInputElement).value,
                      })}
                  />
                {:else}
                  <span class="muted">—</span>
                {/if}
              </td>
              <td class="right">
                <button
                  class="x"
                  aria-label={t('payment.remove')}
                  onclick={() => void invoice.removeTender(i)}
                >
                  ×
                </button>
              </td>
            </tr>
          {:else}
            <tr><td colspan="4" class="empty">{t('payment.noTenders')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="sum">
      <span>{t('payment.paid')} <b class="num">{formatMoney(totals?.paid_total ?? 0)}</b></span>
      {#if onAccount > 0}
        <span>{t('payment.onAccountAmount')} <b class="num">{formatMoney(onAccount)}</b></span>
      {/if}
      <span class="change">{t('payment.change')} <b class="num">{formatMoney(change)}</b></span>
    </div>

    {#if notSaved}
      <p class="notsaved" role="alert">
        {pending.length > 0 ? t('payment.notSavedWarnings') : t('payment.notSaved')}
      </p>
    {/if}
    <WarningBanner warnings={pending} itemCode={(id) => invoice.itemCode(id)} />
    <ErrorPanel errors={invoice.errors} message={invoice.error} />

    <footer>
      <span class="muted hint">
        {#if pending.length === 0}
          {t('payment.hint')} · <kbd>F5</kbd>
          {t('payment.post')} · <kbd>Ctrl+Enter</kbd>
          {t('payment.acknowledge')}
        {/if}
      </span>
      <div class="actions">
        <button class="btn" onclick={onclose}>{t('payment.back')} <kbd>Esc</kbd></button>
        <button
          bind:this={postButton}
          class="btn btn-primary"
          disabled={busy}
          onclick={() => void (pending.length > 0 ? acknowledge() : post())}
        >
          {#if busy}
            {t('common.wait')}
          {:else if pending.length > 0}
            {t('payment.acceptAndPost')} <kbd>Ctrl+Enter</kbd>
          {:else}
            {t('payment.post')} <kbd>F5</kbd>
          {/if}
        </button>
      </div>
    </footer>
  </div>
</Modal>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-height: 0;
  }
  .panel :global(.banner),
  .panel :global(.panel) {
    margin: 0;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
    padding: var(--sp-4) var(--sp-4) 0;
  }
  h2 {
    font-size: calc(18px * var(--fs-scale));
  }
  .due {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
  }
  .big {
    font-size: calc(26px * var(--fs-scale));
    font-weight: 650;
  }
  .notsaved {
    margin: 0 var(--sp-4);
    color: var(--danger);
    font-weight: 600;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    padding: 0 var(--sp-4);
  }
  .tenders {
    margin: 0 var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 3px var(--sp-2);
    border-bottom: 1px solid var(--border);
    text-align: left;
  }
  th {
    background: var(--surface-2);
  }
  th,
  .kind {
    white-space: nowrap;
  }
  .kind {
    font-weight: 600;
    width: 120px;
  }
  .amt {
    width: 132px;
  }
  .cheque {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
  }
  .cheque .input {
    min-width: 90px;
  }
  .right {
    text-align: right;
    width: 32px;
  }
  .x {
    width: 26px;
    height: 26px;
    border: 1px solid var(--border-strong);
    border-radius: 3px;
    background: var(--surface);
    cursor: pointer;
  }
  .empty {
    padding: var(--sp-4);
    text-align: center;
    color: var(--text-muted);
  }
  .sum {
    display: flex;
    gap: var(--sp-5);
    justify-content: flex-end;
    padding: 0 var(--sp-4);
    font-size: var(--fs-small);
  }
  .change b {
    color: var(--primary);
    font-size: calc(17px * var(--fs-scale));
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-top: 1px solid var(--border);
    background: var(--surface-2);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
</style>
