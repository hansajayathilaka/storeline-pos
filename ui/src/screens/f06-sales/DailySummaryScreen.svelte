<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { daySummaryKeys } from './daySummary.keys';
  import { DaySummaryState } from './daySummary.state.svelte';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const summary = new DaySummaryState(
    untrack(() => tab.state),
    businessDate,
  );
  const all = $derived(session.can('reports.sales'));

  onMount(() => void summary.run());

  $effect(() =>
    keys.mount(
      'screen',
      daySummaryKeys({
        run: () => void summary.run(),
        cashUp: () => openCashUp(),
      }),
    ),
  );

  function openCashUp(): void {
    void openScreen('sales.cash_up', {
      date: summary.date,
      user_id: summary.userId ?? null,
    });
  }

  function selectUser(value: string): void {
    summary.userId = value === '' ? undefined : Number(value);
    void summary.run();
  }
</script>

<section class="day">
  <header>
    <div>
      <h1>{t('day.title')}</h1>
      <p class="muted">{t('day.subtitle')}</p>
      {#if !all}<p class="muted small">{t('day.ownOnly')}</p>{/if}
    </div>
    <div class="actions">
      <button class="btn btn-primary" onclick={() => void summary.run()}>
        {t('day.run')} <kbd>F5</kbd>
      </button>
      <button class="btn" onclick={openCashUp}>{t('day.cashUp')} <kbd>Alt+U</kbd></button>
    </div>
  </header>

  <div class="filters">
    <label>
      <span class="th">{t('day.date')}</span>
      <DateInput
        label={t('day.date')}
        value={summary.date}
        {businessDate}
        onchange={(v) => {
          summary.date = v;
          void summary.run();
        }}
        onenter={() => void summary.run()}
      />
    </label>
    {#if all}
      <label>
        <span class="th">{t('day.user')}</span>
        <select
          class="input"
          aria-label={t('day.user')}
          value={summary.userId ?? ''}
          onchange={(e) => selectUser(e.currentTarget.value)}
        >
          <option value="">{t('day.allUsers')}</option>
          {#each summary.data?.available_users ?? [] as u (u.id)}
            <option value={String(u.id)}>{u.code} · {u.full_name}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>

  <ErrorPanel message={summary.error} />

  {#if summary.data}
    <div class="cards">
      <div class="card">
        <span class="th">{t('day.invoices')}</span>
        <span class="val num">{summary.data.invoice_count}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.grossSales')}</span>
        <span class="val num">{formatMoney(summary.data.gross_sales)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.netSales')}</span>
        <span class="val num">{formatMoney(summary.data.net_sales)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.cashSales')}</span>
        <span class="val num">{formatMoney(summary.data.cash_sales)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.creditSales')}</span>
        <span class="val num">{formatMoney(summary.data.credit_sales)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.returns')}</span>
        <span class="val num">{formatMoney(summary.data.returns)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.cheques')}</span>
        <span class="val num">{formatMoney(summary.data.cheques)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.card')}</span>
        <span class="val num">{formatMoney(summary.data.card)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.receipts')}</span>
        <span class="val num">{formatMoney(summary.data.receipts_on_account)}</span>
      </div>
      <div class="card">
        <span class="th">{t('day.cashReceipts')}</span>
        <span class="val num">{formatMoney(summary.data.cash_receipts)}</span>
      </div>
      <div class="card expected">
        <span class="th">{t('day.expectedCash')}</span>
        <span class="val num">{formatMoney(summary.data.expected_cash)}</span>
      </div>
    </div>
    <p class="muted small">
      {t('day.user')}: {summary.data.user_name || t('day.allUsers')}
    </p>
  {:else if summary.loading}
    <p class="muted">{t('common.loading')}</p>
  {/if}
</section>

<style>
  .day {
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
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: var(--sp-3);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--border);
    border-top: 3px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .card.expected {
    border-top-color: var(--primary);
  }
  .val {
    font-size: calc(22px * var(--fs-scale));
    font-weight: 650;
  }
  .small {
    font-size: var(--fs-xs);
  }
</style>
