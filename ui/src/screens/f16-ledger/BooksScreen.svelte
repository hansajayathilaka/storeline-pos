<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { AccountBook, BankAccount, CashAccount } from '../../lib/api/types';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { formatDate, formatMoney, todayColombo } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { openScreen } from '../../lib/shell/navigation';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { bookKeys } from './books.keys';
  import {
    decodeBookChoice,
    encodeBookChoice,
    ledgerErrorKey,
    monthStart,
    rangeIsOrdered,
  } from './ledger.logic';

  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  let choices = $state<{ value: string; label: string }[]>([]);
  let choice = $state('');
  let fromDate = $state(monthStart(today));
  let toDate = $state(today);
  let book = $state<AccountBook | null>(null);
  let error = $state('');
  let cursor = $state(0);
  let accountEl: HTMLSelectElement | undefined = $state();

  onMount(() => {
    void loadAccounts();
    queueMicrotask(() => accountEl?.focus());
  });

  async function loadAccounts(): Promise<void> {
    try {
      const [cash, bank] = await Promise.all([
        api.cashAccounts.list({ include_inactive: false }),
        api.bankAccounts.list({ include_inactive: false }),
      ]);
      choices = [
        ...cash.map((a: CashAccount) => ({
          value: encodeBookChoice({ kind: 'CASH', id: a.id }),
          label: `${t('ledger.books.cashPrefix')} · ${a.name}`,
        })),
        ...bank.map((a: BankAccount) => ({
          value: encodeBookChoice({ kind: 'BANK', id: a.id }),
          label: `${t('ledger.books.bankPrefix')} · ${a.name}`,
        })),
      ];
      const first = choices[0];
      if (!choice && first) choice = first.value;
      await run();
    } catch (e) {
      error = failure(e);
    }
  }

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    return key ? t(key) : t('ledger.error.generic');
  }

  async function run(): Promise<void> {
    error = '';
    const sel = decodeBookChoice(choice);
    if (!sel) {
      book = null;
      return;
    }
    if (!rangeIsOrdered(fromDate, toDate)) {
      error = t('ledger.books.rangeError');
      return;
    }
    const req = {
      account_id: sel.id,
      from_date: fromDate || undefined,
      to_date: toDate || undefined,
    };
    try {
      book = sel.kind === 'CASH' ? await api.books.cash(req) : await api.books.bank(req);
      cursor = 0;
    } catch (e) {
      book = null;
      error = failure(e);
    }
  }

  function openReport(): void {
    const sel = decodeBookChoice(choice);
    if (!sel) return;
    void openScreen(
      'reports.view',
      { id: sel.kind === 'CASH' ? 'cash_book' : 'bank_book' },
      sel.kind === 'CASH' ? t('rep.name.cash_book') : t('rep.name.bank_book'),
    );
  }

  $effect(() =>
    keys.mount(
      'screen',
      bookKeys({
        move: (d) => {
          const max = (book?.lines.length ?? 0) - 1;
          cursor = Math.max(0, Math.min(max, cursor + d));
        },
        run: () => void run(),
        report: () => openReport(),
        focusAccount: () => accountEl?.focus(),
      }),
    ),
  );
</script>

<section class="page">
  <header class="filters">
    <label>
      {t('ledger.books.account')}
      <select bind:this={accountEl} bind:value={choice} onchange={() => void run()}>
        {#each choices as c (c.value)}
          <option value={c.value}>{c.label}</option>
        {/each}
      </select>
    </label>
    <DateInput
      label={t('ledger.books.from')}
      value={fromDate}
      businessDate={today}
      allowFuture
      onchange={(v) => (fromDate = v)}
      onenter={() => void run()}
    />
    <DateInput
      label={t('ledger.books.to')}
      value={toDate}
      businessDate={today}
      allowFuture
      onchange={(v) => (toDate = v)}
      onenter={() => void run()}
    />
    <button type="button" onclick={() => void run()}>{t('legend.refresh')}</button>
    <button type="button" onclick={openReport} disabled={!book}>{t('ledger.books.print')}</button>
  </header>

  <ErrorPanel message={error} />

  {#if book}
    <div class="summary" data-testid="book-summary">
      <span>{t('ledger.books.opening')}: <strong>{formatMoney(book.opening_balance)}</strong></span>
      <span>{t('ledger.books.receipts')}: <strong>{formatMoney(book.receipts)}</strong></span>
      <span>{t('ledger.books.payments')}: <strong>{formatMoney(book.payments)}</strong></span>
      <span>{t('ledger.books.closing')}: <strong>{formatMoney(book.closing_balance)}</strong></span>
    </div>
    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('ledger.books.date')}</th>
            <th>{t('ledger.books.entry')}</th>
            <th>{t('ledger.books.narration')}</th>
            <th class="num">{t('ledger.books.receipt')}</th>
            <th class="num">{t('ledger.books.paymentCol')}</th>
            <th class="num">{t('ledger.books.balance')}</th>
            <th>{t('ledger.books.cleared')}</th>
          </tr>
        </thead>
        <tbody>
          <tr class="opening">
            <td colspan="5">{t('ledger.books.openingRow')}</td>
            <td class="num">{formatMoney(book.opening_balance)}</td>
            <td></td>
          </tr>
          {#each book.lines as line, i (line.entry_id)}
            <tr class:selected={i === cursor} onclick={() => (cursor = i)}>
              <td>{formatDate(line.business_date)}</td>
              <td>{line.entry_number}</td>
              <td>{line.narration || line.description || ''}</td>
              <td class="num">{line.receipt ? formatMoney(line.receipt) : ''}</td>
              <td class="num">{line.payment ? formatMoney(line.payment) : ''}</td>
              <td class="num">{formatMoney(line.running_balance)}</td>
              <td>{line.cleared_date ? formatDate(line.cleared_date) : ''}</td>
            </tr>
          {:else}
            <tr><td colspan="7" class="empty">{t('ledger.books.empty')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .page {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: flex-end;
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .summary {
    display: flex;
    gap: 18px;
  }
  .tablewrap {
    overflow: auto;
    max-height: calc(100vh - 230px);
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
  tr.opening {
    font-style: italic;
  }
  .empty {
    color: var(--muted, #666);
  }
</style>
