<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    BankAccount,
    BankReconciliation,
    BankReconciliationDetail,
  } from '../../lib/api/types';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import { formatDate, formatMoney, todayColombo } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { recDetailKeys, recSetupKeys } from './bankRec.keys';
  import {
    adjustmentAmountIsValid,
    ledgerErrorKey,
    needsDifferenceReason,
    openDraftId,
    reasonIsValid,
  } from './ledger.logic';

  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  const canReconcile = $derived(session.can('gl.bank.reconcile'));

  let accounts = $state.raw<BankAccount[]>([]);
  let list = $state.raw<BankReconciliation[]>([]);
  let detail = $state<BankReconciliationDetail | null>(null);
  let cursor = $state(0);
  let error = $state('');

  const ids = new RequestIds();

  // Setup form
  let bankAccountId = $state<number | null>(null);
  let statementDate = $state(today);
  let statementBalance = $state(0);
  let listCursor = $state(0);

  type Dialog = { kind: 'adjust' } | { kind: 'finish' } | { kind: 'cancel' };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let adjKind = $state<'CHARGE' | 'INTEREST'>('CHARGE');
  let adjAmount = $state(0);
  let adjDate = $state(today);
  let adjDescription = $state('');
  let reason = $state('');

  const rec = $derived(detail?.reconciliation ?? null);
  const isDraft = $derived(rec?.status === 'DRAFT');
  const difference = $derived(rec?.difference ?? 0);

  onMount(() => {
    void refreshAll();
  });

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    const message = (e as { message?: unknown })?.message;
    return typeof message === 'string' ? message : t('ledger.error.generic');
  }

  async function refreshAll(): Promise<void> {
    error = '';
    try {
      const [bank, saved] = await Promise.all([
        api.bankAccounts.list({ include_inactive: false }),
        api.bankRec.list({}),
      ]);
      accounts = bank;
      list = saved.reconciliations;
      const first = accounts[0];
      if (bankAccountId === null && first) bankAccountId = first.id;
      if (detail) await openById(detail.reconciliation.id);
    } catch (e) {
      error = failure(e);
    }
  }

  async function openById(id: number): Promise<void> {
    detail = await api.bankRec.get({ reconciliation_id: id });
    cursor = 0;
  }

  async function start(): Promise<void> {
    if (!inputsReady()) return;
    error = '';
    if (bankAccountId === null) {
      error = t('ledger.rec.pickAccount');
      return;
    }
    if (statementDate > today) {
      error = t('ledger.rec.futureDate');
      return;
    }
    try {
      const body = {
        bank_account_id: bankAccountId,
        statement_date: statementDate,
        statement_balance: statementBalance,
      };
      detail = await ids.send('start', body, (id) =>
        api.bankRec.start({ client_request_id: id, ...body }),
      );
      cursor = 0;
      list = (await api.bankRec.list({})).reconciliations;
    } catch (e) {
      // F16-BR-008: one draft per account. Open that draft instead of failing.
      const existing = openDraftId(e);
      if (existing !== null) {
        await openById(existing);
        toasts.show(t('ledger.rec.openedExisting'));
        return;
      }
      error = failure(e);
    }
  }

  async function openSelected(): Promise<void> {
    const row = list[listCursor];
    if (!row) return;
    error = '';
    try {
      detail =
        row.status === 'FINISHED'
          ? await api.bankRec.report({ reconciliation_id: row.id })
          : await api.bankRec.get({ reconciliation_id: row.id });
      cursor = 0;
    } catch (e) {
      error = failure(e);
    }
  }

  async function toggle(): Promise<void> {
    const line = detail?.lines[cursor];
    if (!detail || !line || !isDraft) return;
    try {
      detail = await api.bankRec.toggle({
        reconciliation_id: detail.reconciliation.id,
        journal_line_id: line.line_id,
        cleared: !line.cleared,
      });
    } catch (e) {
      error = failure(e);
    }
  }

  function openAdjust(): void {
    if (!isDraft) return;
    dialogError = '';
    adjKind = 'CHARGE';
    adjAmount = 0;
    adjDate = rec?.statement_date ?? today;
    adjDescription = '';
    dialog = { kind: 'adjust' };
  }

  async function saveAdjust(): Promise<void> {
    if (!detail || !inputsReady()) return;
    if (!adjustmentAmountIsValid(adjAmount)) {
      dialogError = t('ledger.rec.amountPositive');
      return;
    }
    try {
      const body = {
        reconciliation_id: detail.reconciliation.id,
        kind: adjKind,
        amount: adjAmount,
        business_date: adjDate,
        description: adjDescription.trim() || undefined,
      };
      detail = await ids.send('adjust', body, (id) =>
        api.bankRec.addAdjustment({ client_request_id: id, ...body }),
      );
      dialog = null;
      toasts.show(t('ledger.rec.adjusted'));
    } catch (e) {
      dialogError = failure(e);
    }
  }

  function openFinish(): void {
    if (!isDraft) return;
    error = '';
    reason = '';
    dialogError = '';
    if (needsDifferenceReason(difference)) {
      dialog = { kind: 'finish' };
    } else {
      void finish(undefined);
    }
  }

  async function finish(documented: string | undefined): Promise<void> {
    if (!detail) return;
    try {
      const body = {
        reconciliation_id: detail.reconciliation.id,
        difference_reason: documented,
      };
      detail = await ids.send('finish', body, (id) =>
        api.bankRec.finish({ client_request_id: id, ...body }),
      );
      dialog = null;
      toasts.show(t('ledger.rec.finished'));
      list = (await api.bankRec.list({})).reconciliations;
    } catch (e) {
      dialogError = failure(e);
    }
  }

  async function confirmCancel(): Promise<void> {
    if (!detail) return;
    try {
      detail = await api.bankRec.cancel({ reconciliation_id: detail.reconciliation.id });
      dialog = null;
      toasts.show(t('ledger.rec.cancelled'));
      list = (await api.bankRec.list({})).reconciliations;
    } catch (e) {
      dialogError = failure(e);
    }
  }

  function back(): void {
    if (dialog) return;
    detail = null;
    error = '';
    void refreshAll();
  }

  $effect(() => {
    if (detail) {
      return keys.mount(
        'screen',
        recDetailKeys(
          {
            move: (d) => {
              const max = (detail?.lines.length ?? 0) - 1;
              cursor = Math.max(0, Math.min(max, cursor + d));
            },
            toggle: () => void toggle(),
            adjust: () => openAdjust(),
            finish: () => openFinish(),
            cancel: () => (dialog = { kind: 'cancel' }),
            refresh: () => void refreshAll(),
            back,
            start: () => {},
            open: () => {},
          },
          !!isDraft && canReconcile,
        ),
      );
    }
    return keys.mount(
      'screen',
      recSetupKeys({
        move: (d) => (listCursor = Math.max(0, Math.min(list.length - 1, listCursor + d))),
        toggle: () => {},
        adjust: () => {},
        finish: () => {},
        cancel: () => {},
        refresh: () => void refreshAll(),
        back: () => {},
        start: () => void start(),
        open: () => void openSelected(),
      }),
    );
  });

  $effect(() =>
    keys.mount(
      'dialog',
      dialog
        ? [
            { keys: 'escape', handler: () => ((dialog = null), true), legend: 'legend.close' },
            {
              keys: 'f2',
              handler: () => {
                if (dialog?.kind === 'adjust') void saveAdjust();
                else if (dialog?.kind === 'finish') {
                  if (!reasonIsValid(reason)) {
                    dialogError = t('ledger.rec.reasonLength');
                  } else void finish(reason.trim());
                } else void confirmCancel();
                return true;
              },
              legend: 'legend.save',
            },
          ]
        : [],
    ),
  );

  const DIFF_CLASS = $derived(difference === 0 ? 'ok' : 'warn');
</script>

<section class="page">
  <ErrorPanel message={error} />

  {#if !detail}
    <div class="setup">
      <h1>{t('ledger.rec.title')}</h1>
      <div class="form-row">
        <label>
          {t('ledger.rec.bankAccount')}
          <select bind:value={bankAccountId} disabled={!canReconcile}>
            {#each accounts as a (a.id)}
              <option value={a.id}>{a.name} ({a.gl_account_code})</option>
            {/each}
          </select>
        </label>
        <DateInput
          label={t('ledger.rec.statementDate')}
          value={statementDate}
          businessDate={today}
          disabled={!canReconcile}
          onchange={(v) => (statementDate = v)}
        />
        <MoneyInput
          label={t('ledger.rec.statementBalance')}
          value={statementBalance}
          allowNegative
          disabled={!canReconcile}
          onchange={(v) => (statementBalance = v)}
        />
        <button type="button" class="primary" disabled={!canReconcile} onclick={() => void start()}>
          {t('ledger.rec.start')}
        </button>
      </div>
      {#if !canReconcile}
        <p class="hint">{t('ledger.rec.readOnly')}</p>
      {/if}

      <h2>{t('ledger.rec.recent')}</h2>
      <div class="tablewrap">
        <table>
          <thead>
            <tr>
              <th>{t('ledger.rec.bankAccount')}</th>
              <th>{t('ledger.rec.statementDate')}</th>
              <th class="num">{t('ledger.rec.statementBalance')}</th>
              <th class="num">{t('ledger.rec.difference')}</th>
              <th>{t('ledger.rec.status')}</th>
            </tr>
          </thead>
          <tbody>
            {#each list as r, i (r.id)}
              <tr
                class:selected={i === listCursor}
                onclick={() => (listCursor = i)}
                ondblclick={() => void openSelected()}
              >
                <td>{r.bank_account_name}</td>
                <td>{formatDate(r.statement_date)}</td>
                <td class="num">{formatMoney(r.statement_balance)}</td>
                <td class="num">{formatMoney(r.difference)}</td>
                <td>{t(`ledger.rec.status.${r.status}`)}</td>
              </tr>
            {:else}
              <tr><td colspan="5" class="empty">{t('ledger.rec.empty')}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="hint">{t('ledger.rec.keysHint')}</p>
    </div>
  {:else if rec}
    <header class="rec-head">
      <h1>{rec.bank_account_name} · {formatDate(rec.statement_date)}</h1>
      <span class="status">{t(`ledger.rec.status.${rec.status}`)}</span>
    </header>
    <div class="figures" data-testid="rec-figures">
      <span>
        {t('ledger.rec.statementBalance')}: <strong>{formatMoney(rec.statement_balance)}</strong>
      </span>
      <span>{t('ledger.rec.bookBalance')}: <strong>{formatMoney(rec.book_balance)}</strong></span>
      <span>
        {t('ledger.rec.outstandingDeposits')}:
        <strong>{formatMoney(detail.outstanding_deposits)}</strong>
      </span>
      <span>
        {t('ledger.rec.outstandingPayments')}:
        <strong>{formatMoney(detail.outstanding_payments)}</strong>
      </span>
      <span>{t('ledger.rec.expected')}: <strong>{formatMoney(rec.expected_balance)}</strong></span>
      <span class={DIFF_CLASS} data-testid="rec-difference">
        {t('ledger.rec.difference')}: <strong>{formatMoney(rec.difference)}</strong>
        {difference === 0 ? t('ledger.rec.balanced') : t('ledger.rec.notBalanced')}
      </span>
    </div>
    {#if rec.difference_reason}
      <p class="hint">{t('ledger.rec.reasonSaved')}: {rec.difference_reason}</p>
    {/if}

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('ledger.rec.tick')}</th>
            <th>{t('ledger.books.date')}</th>
            <th>{t('ledger.books.entry')}</th>
            <th>{t('ledger.books.narration')}</th>
            <th class="num">{t('ledger.books.receipt')}</th>
            <th class="num">{t('ledger.books.paymentCol')}</th>
            <th>{t('ledger.books.cleared')}</th>
          </tr>
        </thead>
        <tbody>
          {#each detail.lines as line, i (line.line_id)}
            <tr class:selected={i === cursor} onclick={() => (cursor = i)}>
              <td>{line.cleared ? '☑' : '☐'}</td>
              <td>{formatDate(line.business_date)}</td>
              <td>{line.entry_number}</td>
              <td>{line.narration || line.description || ''}</td>
              <td class="num">{line.debit ? formatMoney(line.debit) : ''}</td>
              <td class="num">{line.credit ? formatMoney(line.credit) : ''}</td>
              <td>{line.cleared_date ? formatDate(line.cleared_date) : ''}</td>
            </tr>
          {:else}
            <tr><td colspan="7" class="empty">{t('ledger.rec.noLines')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="hint">{isDraft ? t('ledger.rec.keysDraft') : t('ledger.rec.keysClosed')}</p>
  {/if}
</section>

{#if dialog?.kind === 'adjust'}
  <Modal label={t('ledger.rec.adjustTitle')} width={460} onbackdrop={() => (dialog = null)}>
    <div class="form">
      <ErrorPanel message={dialogError} />
      <label>
        {t('ledger.rec.adjustKind')}
        <select bind:value={adjKind}>
          <option value="CHARGE">{t('ledger.rec.kind.CHARGE')}</option>
          <option value="INTEREST">{t('ledger.rec.kind.INTEREST')}</option>
        </select>
      </label>
      <MoneyInput
        label={t('ledger.rec.adjustAmount')}
        value={adjAmount}
        onchange={(v) => (adjAmount = v)}
      />
      <DateInput
        label={t('ledger.rec.adjustDate')}
        value={adjDate}
        businessDate={today}
        onchange={(v) => (adjDate = v)}
      />
      <label>
        {t('ledger.rec.adjustNote')}
        <input bind:value={adjDescription} maxlength="200" />
      </label>
      <p class="hint">{t('ledger.rec.adjustHint')}</p>
    </div>
  </Modal>
{:else if dialog?.kind === 'finish'}
  <Modal label={t('ledger.rec.finishTitle')} width={460} onbackdrop={() => (dialog = null)}>
    <div class="form">
      <ErrorPanel message={dialogError} />
      <p>{t('ledger.rec.differenceReasonNeeded', { amount: formatMoney(difference) })}</p>
      <label>
        {t('ledger.rec.reason')}
        <input bind:value={reason} maxlength="200" data-testid="difference-reason" />
      </label>
    </div>
  </Modal>
{:else if dialog?.kind === 'cancel'}
  <Modal label={t('ledger.rec.cancelTitle')} width={420} onbackdrop={() => (dialog = null)}>
    <div class="form">
      <ErrorPanel message={dialogError} />
      <p>{t('ledger.rec.cancelHint')}</p>
    </div>
  </Modal>
{/if}

<style>
  .page {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h1 {
    font-size: 1.1rem;
    margin: 0;
  }
  h2 {
    font-size: 1rem;
    margin: 8px 0 0;
  }
  .setup,
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .form-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: flex-end;
  }
  .form-row label,
  .form label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .rec-head {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  .figures {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }
  .ok {
    color: var(--ok, #1b7f3b);
  }
  .warn {
    color: var(--warn, #b45309);
    font-weight: 600;
  }
  .tablewrap {
    overflow: auto;
    max-height: calc(100vh - 300px);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    padding: 3px 8px;
    border-bottom: 1px solid var(--line, #ddd);
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  tr.selected {
    background: var(--focus-bg, #e8f0fe);
  }
  .empty,
  .hint {
    color: var(--muted, #666);
  }
</style>
