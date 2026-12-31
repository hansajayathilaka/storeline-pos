<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { BankAccount, BankRef, CashAccount } from '../../lib/api/types';
  import { isApiError } from '../../lib/api/transport';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { accountKeys } from './accounts.keys';
  import { ledgerErrorKey } from './ledger.logic';

  // The accounts screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const canManage = $derived(session.can('gl.accounts.manage'));

  type Row = { kind: 'BANK'; account: BankAccount } | { kind: 'CASH'; account: CashAccount };
  let rows = $state.raw<Row[]>([]);
  let banks = $state.raw<BankRef[]>([]);
  let cursor = $state(0);
  let error = $state('');
  let includeInactive = $state(false);

  /** The open dialog: a new or existing account. */
  type Dialog =
    | { mode: 'new-bank' }
    | { mode: 'new-cash' }
    | { mode: 'edit-bank'; account: BankAccount }
    | { mode: 'edit-cash'; account: CashAccount };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let name = $state('');
  let bankId = $state<number | ''>('');
  let branch = $state('');
  let accountNo = $state('');
  let nextChequeNo = $state('');
  let active = $state(true);

  onMount(() => {
    void run();
    void api.bankRefs().then(
      (list) => (banks = list),
      () => (banks = []),
    );
  });

  async function run(): Promise<void> {
    error = '';
    try {
      const [bank, cash] = await Promise.all([
        api.bankAccounts.list({ include_inactive: includeInactive }),
        api.cashAccounts.list({ include_inactive: includeInactive }),
      ]);
      rows = [
        ...bank.map((account): Row => ({ kind: 'BANK', account })),
        ...cash.map((account): Row => ({ kind: 'CASH', account })),
      ];
      cursor = Math.min(cursor, Math.max(0, rows.length - 1));
    } catch (e) {
      error = failure(e);
    }
  }

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('ledger.error.generic');
  }

  function openNew(mode: 'new-bank' | 'new-cash'): void {
    if (!canManage) return;
    name = '';
    bankId = '';
    branch = '';
    accountNo = '';
    nextChequeNo = '';
    active = true;
    dialogError = '';
    dialog = { mode };
  }

  function openEdit(): void {
    const row = rows[cursor];
    if (!row || !canManage) return;
    dialogError = '';
    name = row.account.name;
    active = row.account.is_active;
    if (row.kind === 'BANK') {
      bankId = row.account.bank_id ?? '';
      branch = row.account.branch ?? '';
      accountNo = row.account.account_no;
      nextChequeNo = row.account.next_cheque_no?.toString() ?? '';
      dialog = { mode: 'edit-bank', account: row.account };
    } else {
      dialog = { mode: 'edit-cash', account: row.account };
    }
  }

  const ids = new RequestIds();

  async function save(): Promise<void> {
    if (!dialog) return;
    if (!name.trim()) {
      dialogError = t('ledger.error.nameRequired');
      return;
    }
    try {
      if (dialog.mode === 'new-bank') {
        if (bankId === '' || !accountNo.trim()) {
          dialogError = t('ledger.error.bankRequired');
          return;
        }
        const body = {
          name: name.trim(),
          bank_id: Number(bankId),
          branch: branch.trim() || undefined,
          account_no: accountNo.trim(),
          next_cheque_no: nextChequeNo ? Number(nextChequeNo) : undefined,
        };
        await ids.send('bank', body, (id) =>
          api.bankAccounts.create({ client_request_id: id, ...body }),
        );
      } else if (dialog.mode === 'new-cash') {
        const body = { name: name.trim() };
        await ids.send('cash', body, (id) =>
          api.cashAccounts.create({ client_request_id: id, ...body }),
        );
      } else if (dialog.mode === 'edit-bank') {
        await api.bankAccounts.update({
          id: dialog.account.id,
          name: name.trim(),
          bank_id: bankId === '' ? undefined : Number(bankId),
          branch: branch.trim(),
          account_no: accountNo.trim(),
          next_cheque_no: nextChequeNo ? Number(nextChequeNo) : undefined,
          is_active: active,
          row_version: dialog.account.row_version,
        });
      } else {
        await api.cashAccounts.update({
          id: dialog.account.id,
          name: name.trim(),
          is_active: active,
          row_version: dialog.account.row_version,
        });
      }
      dialog = null;
      toasts.show(t('ledger.saved'));
      await run();
    } catch (e) {
      dialogError = failure(e);
    }
  }

  $effect(() =>
    keys.mount(
      'screen',
      accountKeys({
        move: (d) => (cursor = Math.max(0, Math.min(rows.length - 1, cursor + d))),
        newBank: () => openNew('new-bank'),
        newCash: () => openNew('new-cash'),
        edit: () => openEdit(),
        run: () => void run(),
      }),
    ),
  );

  $effect(() =>
    keys.mount(
      'dialog',
      dialog
        ? [
            { keys: 'escape', handler: () => ((dialog = null), true), legend: 'legend.close' },
            { keys: 'f2', handler: () => (void save(), true), legend: 'legend.save' },
          ]
        : [],
    ),
  );

  const isBankDialog = $derived(dialog?.mode === 'new-bank' || dialog?.mode === 'edit-bank');
  const isEdit = $derived(dialog?.mode === 'edit-bank' || dialog?.mode === 'edit-cash');
</script>

<section class="page">
  <header class="head">
    <h1>{t('ledger.accounts.title')}</h1>
    <label class="check">
      <input type="checkbox" bind:checked={includeInactive} onchange={() => void run()} />
      {t('ledger.accounts.showInactive')}
    </label>
  </header>

  <ErrorPanel message={error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('ledger.accounts.kind')}</th>
          <th>{t('ledger.accounts.name')}</th>
          <th>{t('ledger.accounts.bank')}</th>
          <th>{t('ledger.accounts.accountNo')}</th>
          <th>{t('ledger.accounts.glCode')}</th>
          <th>{t('ledger.accounts.nextCheque')}</th>
          <th>{t('ledger.accounts.status')}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row, i (row.kind + row.account.id)}
          <tr class:selected={i === cursor} onclick={() => (cursor = i)} ondblclick={openEdit}>
            <td>
              {row.kind === 'BANK' ? t('ledger.accounts.bankKind') : t('ledger.accounts.cashKind')}
            </td>
            <td>{row.account.name}</td>
            <td>{row.kind === 'BANK' ? (row.account.bank_name ?? '') : ''}</td>
            <td>{row.kind === 'BANK' ? row.account.account_no : ''}</td>
            <td>{row.account.gl_account_code}</td>
            <td>{row.kind === 'BANK' ? (row.account.next_cheque_no ?? '') : ''}</td>
            <td>
              {row.account.is_active ? t('ledger.accounts.active') : t('ledger.accounts.inactive')}
            </td>
          </tr>
        {:else}
          <tr><td colspan="7" class="empty">{t('ledger.accounts.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>

  {#if !canManage}
    <p class="hint">{t('ledger.accounts.readOnly')}</p>
  {/if}
</section>

{#if dialog}
  <Modal
    label={isEdit ? t('ledger.accounts.editTitle') : t('ledger.accounts.newTitle')}
    width={520}
    onbackdrop={() => (dialog = null)}
  >
    <div class="form">
      <ErrorPanel message={dialogError} />
      <label>
        {t('ledger.accounts.name')}
        <input bind:value={name} data-testid="account-name" />
      </label>
      {#if isBankDialog}
        <label>
          {t('ledger.accounts.bank')}
          <select bind:value={bankId}>
            <option value="">{t('ledger.accounts.pickBank')}</option>
            {#each banks as b (b.id)}
              <option value={b.id}>{b.name}</option>
            {/each}
          </select>
        </label>
        <label>
          {t('ledger.accounts.branch')}
          <input bind:value={branch} />
        </label>
        <label>
          {t('ledger.accounts.accountNo')}
          <input bind:value={accountNo} />
        </label>
        <label>
          {t('ledger.accounts.nextCheque')}
          <input inputmode="numeric" bind:value={nextChequeNo} />
        </label>
      {/if}
      {#if isEdit}
        <label class="check">
          <input type="checkbox" bind:checked={active} />
          {t('ledger.accounts.active')}
        </label>
      {/if}
      <p class="hint">{t('ledger.accounts.glNote')}</p>
      <div class="actions">
        <button type="button" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
        <button type="button" class="primary" onclick={() => void save()}>
          {t('common.save')}
        </button>
      </div>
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
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h1 {
    font-size: 1.1rem;
    margin: 0;
  }
  .tablewrap {
    overflow: auto;
    max-height: calc(100vh - 160px);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    padding: 4px 8px;
    border-bottom: 1px solid var(--line, #ddd);
  }
  tr.selected {
    background: var(--focus-bg, #e8f0fe);
  }
  .empty,
  .hint {
    color: var(--muted, #666);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .form label.check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
