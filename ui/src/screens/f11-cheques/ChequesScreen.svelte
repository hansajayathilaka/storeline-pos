<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    BankAccount,
    Cheque,
    ChequeDueFilter,
    ChequeReturnReason,
    ChequeStatus,
  } from '../../lib/api/types';
  import { formatDate, formatMoney, todayColombo } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { chequeKeys } from './cheques.keys';
  import { ChequesState, type ActionOutcome } from './cheques.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new ChequesState(untrack(() => tab.state));
  const today = todayColombo();

  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let banks = $state.raw<BankAccount[]>([]);

  /** The open dialog, if any. */
  type Dialog =
    | { kind: 'deposit' }
    | { kind: 'redeposit' }
    | { kind: 'return' }
    | { kind: 'close' }
    | { kind: 'cancel' };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let bankId = $state<number | null>(null);
  let depositDate = $state(today);
  let depositId = $state<number | undefined>(undefined);
  let approvalDepositId = $state<number | null>(null);
  let returnReason = $state<ChequeReturnReason>('INSUFFICIENT_FUNDS');
  let charges = $state(0);
  let recover = $state(false);
  let reasonText = $state('');

  const RETURN_REASONS: ChequeReturnReason[] = [
    'INSUFFICIENT_FUNDS',
    'SIGNATURE',
    'STALE',
    'STOPPED',
    'OTHER',
  ];
  const STATUSES: ChequeStatus[] = [
    'RECEIVED',
    'PDC',
    'DEPOSITED',
    'CLEARED',
    'RETURNED',
    'ISSUED',
    'CANCELLED',
    'CLOSED',
  ];
  const DUES: ChequeDueFilter[] = ['ALL', 'TODAY', 'OVERDUE', 'NEXT7'];

  onMount(() => {
    void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      chequeKeys({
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
        run: () => void vm.run(),
        mark: () => markCurrent(),
        deposit: () => openDeposit(),
        clear: () => void clear(),
        returnCheque: () => openReturn(),
        redeposit: () => openRedeposit(),
        closeOrCancel: () => openCloseOrCancel(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function markCurrent(): void {
    const c = vm.current();
    if (c && (c.status === 'RECEIVED' || c.status === 'PDC')) vm.toggleMark(c.id);
  }

  async function loadBanks(): Promise<void> {
    try {
      banks = (await api.bankAccounts.list({ include_inactive: false })).filter((b) => b.is_active);
      if (bankId === null && banks.length > 0) bankId = banks[0]?.id ?? null;
    } catch {
      banks = [];
    }
  }

  function openDialogFor(kind: Dialog['kind']): void {
    dialogError = '';
    depositId = undefined;
    approvalDepositId = null;
    dialog = { kind };
  }

  async function openDeposit(): Promise<void> {
    if (vm.depositTargets().length === 0) {
      toasts.show(t('cheques.depositNeedsHeld'), 'warning');
      return;
    }
    await loadBanks();
    depositDate = today;
    openDialogFor('deposit');
  }

  async function submitDeposit(): Promise<void> {
    if (!inputsReady()) return;
    const targets = vm.depositTargets();
    if (bankId === null) {
      dialogError = t('cheques.bankRequired');
      return;
    }
    const outcome: ActionOutcome = await vm.perform({
      cheque_id: targets[0]?.id ?? 0,
      action: 'DEPOSIT',
      bank_account_id: bankId,
      cheque_ids: targets.map((c) => c.id),
      business_date: depositDate,
      ...(depositId !== undefined ? { deposit_id: depositId } : {}),
    });
    afterOutcome(outcome, () => {
      dialog = null;
      vm.marked = [];
      toasts.show(
        targets.length > 1
          ? t('cheques.depositedMany', { n: targets.length })
          : t('cheques.deposited'),
        'success',
      );
    });
  }

  /** A refusal the approval can fix opens the supervisor's approval; anything else stays in the dialog. */
  function afterOutcome(outcome: ActionOutcome, onDone: () => void): void {
    if (outcome.ok) {
      onDone();
    } else if ('approval' in outcome) {
      approvalDepositId = outcome.approval.depositId ?? null;
      depositId = outcome.approval.depositId;
    } else {
      dialogError = outcome.error;
    }
  }

  async function onDepositApproved(token: string): Promise<void> {
    approvalDepositId = null;
    const targets = vm.depositTargets();
    const outcome = await vm.perform({
      cheque_id: targets[0]?.id ?? 0,
      action: 'DEPOSIT',
      bank_account_id: bankId ?? undefined,
      cheque_ids: targets.map((c) => c.id),
      business_date: depositDate,
      ...(depositId !== undefined ? { deposit_id: depositId } : {}),
      approval_token: token,
    });
    afterOutcome(outcome, () => {
      dialog = null;
      vm.marked = [];
      toasts.show(t('cheques.deposited'), 'success');
    });
  }

  async function clear(): Promise<void> {
    const cheque = vm.current();
    if (!cheque || !canClear(cheque)) return;
    const outcome = await vm.perform({ cheque_id: cheque.id, action: 'CLEAR' });
    if (outcome.ok) toasts.show(t('cheques.cleared'), 'success');
    else if ('error' in outcome) toasts.show(outcome.error, 'warning');
  }

  function openReturn(): void {
    const cheque = vm.current();
    if (!cheque || cheque.status !== 'DEPOSITED') {
      toasts.show(t('cheques.returnOnlyDeposited'), 'warning');
      return;
    }
    returnReason = 'INSUFFICIENT_FUNDS';
    charges = 0;
    recover = cheque.customer_id !== null;
    reasonText = '';
    openDialogFor('return');
  }

  async function submitReturn(): Promise<void> {
    if (!inputsReady()) return;
    const cheque = vm.current();
    if (!cheque) return;
    const outcome = await vm.perform({
      cheque_id: cheque.id,
      action: 'RETURN',
      return_reason: returnReason,
      charges,
      recover,
      business_date: today,
      ...(reasonText.trim() !== '' ? { reason: reasonText.trim() } : {}),
    });
    afterOutcome(outcome, () => {
      dialog = null;
      toasts.show(t('cheques.returned'), 'success');
    });
  }

  async function openRedeposit(): Promise<void> {
    const cheque = vm.current();
    if (!cheque || cheque.status !== 'RETURNED') {
      toasts.show(t('cheques.redepositOnlyReturned'), 'warning');
      return;
    }
    await loadBanks();
    depositDate = today;
    openDialogFor('redeposit');
  }

  async function submitRedeposit(): Promise<void> {
    if (!inputsReady()) return;
    const cheque = vm.current();
    if (!cheque || bankId === null) {
      dialogError = t('cheques.bankRequired');
      return;
    }
    const outcome = await vm.perform({
      cheque_id: cheque.id,
      action: 'REDEPOSIT',
      bank_account_id: bankId,
      business_date: depositDate,
    });
    afterOutcome(outcome, () => {
      dialog = null;
      toasts.show(t('cheques.redeposited'), 'success');
    });
  }

  /** Alt+X: a returned cheque is closed (settled another way); an issued cheque is cancelled. */
  function openCloseOrCancel(): void {
    const cheque = vm.current();
    if (!cheque) return;
    if (cheque.status === 'RETURNED') openDialogFor('close');
    else if (cheque.status === 'ISSUED') openDialogFor('cancel');
    else toasts.show(t('cheques.closeOnlyReturnedOrIssued'), 'warning');
    reasonText = '';
  }

  async function submitReasonAction(action: 'CLOSE' | 'ISSUED_CANCEL'): Promise<void> {
    const cheque = vm.current();
    if (!cheque) return;
    if (reasonText.trim() === '') {
      dialogError = t('cheques.reasonRequired');
      return;
    }
    const outcome = await vm.perform({ cheque_id: cheque.id, action, reason: reasonText.trim() });
    afterOutcome(outcome, () => {
      dialog = null;
      toasts.show(
        action === 'CLOSE' ? t('cheques.closed') : t('cheques.issuedCancelled'),
        'success',
      );
    });
  }

  function canDeposit(c: Cheque): boolean {
    return c.status === 'RECEIVED' || c.status === 'PDC';
  }
  function canClear(c: Cheque): boolean {
    return c.status === 'DEPOSITED' || c.status === 'ISSUED';
  }
  function canReturn(c: Cheque): boolean {
    return c.status === 'DEPOSITED';
  }
  function statusClass(c: Cheque): string {
    return c.status.toLowerCase();
  }
  const depositTotal = $derived(vm.depositTargets().reduce((sum, c) => sum + c.amount, 0));
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('cheques.title')}</h1>
      <p class="muted">{t('cheques.subtitle')}</p>
    </div>
    <div class="tools">
      <button
        class="btn"
        disabled={vm.depositTargets().length === 0 || vm.busy}
        onclick={() => void openDeposit()}
      >
        {t('cheques.deposit')} <kbd>F6</kbd>
      </button>
      <button
        class="btn"
        disabled={!vm.current() || !canClear(vm.current()!) || vm.busy}
        onclick={() => void clear()}
      >
        {t('cheques.clear')} <kbd>F7</kbd>
      </button>
      <button
        class="btn"
        disabled={!vm.current() || !canReturn(vm.current()!) || vm.busy}
        onclick={openReturn}
      >
        {t('cheques.return')} <kbd>F8</kbd>
      </button>
      <button class="btn" disabled={vm.busy} onclick={() => void openRedeposit()}>
        {t('cheques.redeposit')} <kbd>Alt+E</kbd>
      </button>
      <button class="btn" disabled={vm.busy} onclick={() => openCloseOrCancel()}>
        {t('cheques.closeOrCancel')} <kbd>Alt+X</kbd>
      </button>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('cheques.query')}</span>
      <input
        bind:this={queryEl}
        class="input"
        placeholder={t('cheques.queryPlaceholder')}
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
      <span class="th">{t('cheques.status')}</span>
      <select
        class="input"
        aria-label={t('cheques.status')}
        bind:value={vm.filters.status}
        onchange={() => void vm.run()}
      >
        <option value="ALL">{t('cheques.statusAll')}</option>
        {#each STATUSES as status (status)}
          <option value={status}>{t(`cheques.status.${status}`)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="th">{t('cheques.direction')}</span>
      <select
        class="input"
        aria-label={t('cheques.direction')}
        bind:value={vm.filters.direction}
        onchange={() => void vm.run()}
      >
        <option value="ALL">{t('cheques.directionAll')}</option>
        <option value="IN">{t('cheques.direction.IN')}</option>
        <option value="OUT">{t('cheques.direction.OUT')}</option>
      </select>
    </label>
    <label>
      <span class="th">{t('cheques.due')}</span>
      <select
        class="input"
        aria-label={t('cheques.due')}
        bind:value={vm.filters.due}
        onchange={() => void vm.run()}
      >
        {#each DUES as due (due)}
          <option value={due}>{t(`cheques.due.${due}`)}</option>
        {/each}
      </select>
    </label>
  </div>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th class="mark" aria-label={t('cheques.mark')}></th>
          <th>{t('cheques.dueDate')}</th>
          <th>{t('cheques.chequeNo')}</th>
          <th>{t('cheques.bank')}</th>
          <th>{t('cheques.party')}</th>
          <th>{t('cheques.direction')}</th>
          <th class="num">{t('cheques.amount')}</th>
          <th>{t('cheques.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each vm.rows as cheque, i (cheque.id)}
          <tr
            data-row={i}
            tabindex={i === vm.cursor ? 0 : -1}
            class:cur={i === vm.cursor}
            onfocus={() => (vm.cursor = i)}
            onclick={() => (vm.cursor = i)}
          >
            <td class="mark">
              {#if canDeposit(cheque)}
                <input
                  type="checkbox"
                  aria-label={t('cheques.markRow', { no: cheque.cheque_no })}
                  checked={vm.marked.includes(cheque.id)}
                  onclick={(e) => e.stopPropagation()}
                  onchange={() => vm.toggleMark(cheque.id)}
                />
              {/if}
            </td>
            <td class="mono">{formatDate(cheque.cheque_date)}</td>
            <td class="mono">{cheque.cheque_no}</td>
            <td>{cheque.bank}<span class="muted"> · {cheque.branch}</span></td>
            <td>{cheque.customer_name ?? cheque.supplier_name ?? cheque.payee}</td>
            <td>{t(`cheques.direction.${cheque.direction}`)}</td>
            <td class="num mono">{formatMoney(cheque.amount)}</td>
            <td>
              <span class="pill {statusClass(cheque)}">{t(`cheques.status.${cheque.status}`)}</span>
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="8" class="empty">
              {vm.loading ? t('common.loading') : t('cheques.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>Space</kbd>
    {t('legend.markCheque')} · <kbd>F6</kbd>
    {t('legend.deposit')} · <kbd>F7</kbd>
    {t('legend.clearCheque')} · <kbd>F8</kbd>
    {t('legend.returnCheque')} · <kbd>Alt+E</kbd>
    {t('legend.redeposit')} · <kbd>Alt+X</kbd>
    {t('legend.closeCheque')}
  </p>
</section>

{#if dialog?.kind === 'deposit'}
  <Modal
    label={t('cheques.deposit')}
    width={520}
    onbackdrop={() => (dialog = null)}
    bindings={[
      {
        keys: 'escape',
        handler: () => {
          dialog = null;
        },
        legend: 'legend.close',
      },
    ]}
  >
    <div class="dialog">
      <h2>{t('cheques.depositTitle')}</h2>
      <p class="muted">
        {t('cheques.depositSummary', { n: vm.depositTargets().length })}
        · <strong class="mono">{formatMoney(depositTotal)}</strong>
      </p>
      <ErrorPanel message={dialogError} />
      <label>
        <span class="th">{t('cheques.bankAccount')}</span>
        <select class="input" data-autofocus bind:value={bankId}>
          {#each banks as bank (bank.id)}
            <option value={bank.id}>{bank.name} · {bank.account_no}</option>
          {/each}
        </select>
      </label>
      <label>
        <span class="th">{t('cheques.depositDate')}</span>
        <DateInput
          value={depositDate}
          businessDate={today}
          label={t('cheques.depositDate')}
          allowFuture
          onchange={(v) => (depositDate = v)}
        />
      </label>
      <div class="actions">
        <button class="btn" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void submitDeposit()}>
          {t('cheques.deposit')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{:else if dialog?.kind === 'redeposit'}
  <Modal
    label={t('cheques.redeposit')}
    width={460}
    onbackdrop={() => (dialog = null)}
    bindings={[
      {
        keys: 'escape',
        handler: () => {
          dialog = null;
        },
        legend: 'legend.close',
      },
    ]}
  >
    <div class="dialog">
      <h2>{t('cheques.redepositTitle')}</h2>
      <ErrorPanel message={dialogError} />
      <label>
        <span class="th">{t('cheques.bankAccount')}</span>
        <select class="input" data-autofocus bind:value={bankId}>
          {#each banks as bank (bank.id)}
            <option value={bank.id}>{bank.name} · {bank.account_no}</option>
          {/each}
        </select>
      </label>
      <div class="actions">
        <button class="btn" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" onclick={() => void submitRedeposit()}>
          {t('cheques.redeposit')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{:else if dialog?.kind === 'return'}
  <Modal
    label={t('cheques.return')}
    width={480}
    onbackdrop={() => (dialog = null)}
    bindings={[
      {
        keys: 'escape',
        handler: () => {
          dialog = null;
        },
        legend: 'legend.close',
      },
    ]}
  >
    <div class="dialog">
      <h2>{t('cheques.returnTitle')}</h2>
      <p class="muted">{t('cheques.returnHint')}</p>
      <ErrorPanel message={dialogError} />
      <label>
        <span class="th">{t('cheques.returnReason')}</span>
        <select class="input" data-autofocus bind:value={returnReason}>
          {#each RETURN_REASONS as r (r)}
            <option value={r}>{t(`cheques.returnReason.${r}`)}</option>
          {/each}
        </select>
      </label>
      <label>
        <span class="th">{t('cheques.charges')}</span>
        <MoneyInput value={charges} label={t('cheques.charges')} onchange={(c) => (charges = c)} />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={recover} />
        {t('cheques.recover')}
      </label>
      <label>
        <span class="th">{t('cheques.note')}</span>
        <input
          class="input"
          aria-label={t('cheques.note')}
          placeholder={t('cheques.notePlaceholder')}
          bind:value={reasonText}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void submitReturn();
            }
          }}
        />
      </label>
      <div class="actions">
        <button class="btn" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" onclick={() => void submitReturn()}>
          {t('cheques.return')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{:else if dialog?.kind === 'close' || dialog?.kind === 'cancel'}
  <Modal
    label={dialog.kind === 'close' ? t('cheques.close') : t('cheques.issuedCancel')}
    width={460}
    onbackdrop={() => (dialog = null)}
    bindings={[
      {
        keys: 'escape',
        handler: () => {
          dialog = null;
        },
        legend: 'legend.close',
      },
    ]}
  >
    <div class="dialog">
      <h2>{dialog.kind === 'close' ? t('cheques.closeTitle') : t('cheques.issuedCancelTitle')}</h2>
      <ErrorPanel message={dialogError} />
      <label>
        <span class="th">{t('cheques.reason')}</span>
        <input
          class="input"
          data-autofocus
          aria-label={t('cheques.reason')}
          placeholder={t('cheques.reasonPlaceholder')}
          bind:value={reasonText}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void submitReasonAction(dialog?.kind === 'close' ? 'CLOSE' : 'ISSUED_CANCEL');
            }
          }}
        />
      </label>
      <div class="actions">
        <button class="btn" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
        <button
          class="btn btn-primary"
          onclick={() =>
            void submitReasonAction(dialog?.kind === 'close' ? 'CLOSE' : 'ISSUED_CANCEL')}
        >
          {dialog.kind === 'close' ? t('cheques.close') : t('cheques.issuedCancel')}
          <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if approvalDepositId !== null}
  <ApprovalDialog
    action="cheques.deposit.early"
    actionLabel={t('cheques.approveEarlyTitle')}
    details={t('cheques.approveEarlyDetails')}
    entityType="bank_deposit"
    entityId={approvalDepositId}
    onapproved={(token) => void onDepositApproved(token)}
    onclose={() => (approvalDepositId = null)}
  />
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
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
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
    flex: 1 1 150px;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 2 1 240px;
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
  th.mark,
  td.mark {
    width: 36px;
    padding: 0 var(--sp-2);
    text-align: center;
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tbody tr {
    cursor: pointer;
  }
  .pill.received,
  .pill.pdc {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.deposited {
    background: var(--surface-2);
    color: var(--text);
  }
  .pill.cleared {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.returned,
  .pill.cancelled {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .pill.issued {
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
  }
  .dialog label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dialog label.check {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
</style>
