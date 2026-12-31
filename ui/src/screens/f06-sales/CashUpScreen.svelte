<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { DaySummaryUser } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { cashUpKeys } from './cashUp.keys';
  import { CashUpState } from './cashUp.state.svelte';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const businessDate = session.businessDate;
  const initialUser = typeof params.user_id === 'number' ? params.user_id : session.user?.id;
  const cash = new CashUpState(
    untrack(() => tab.state),
    businessDate,
    initialUser,
  );
  const all = $derived(session.can('reports.sales'));

  let approvalOpen = $state(false);
  let availableUsers = $state.raw<DaySummaryUser[]>([]);

  onMount(() => void load());

  async function load(): Promise<void> {
    await cash.load();
    if (all) {
      try {
        const summary = await api.sales.daySummary({ date: cash.date });
        availableUsers = summary.available_users;
      } catch {
        availableUsers = [];
      }
    }
  }

  $effect(() =>
    keys.mount(
      'screen',
      cashUpKeys({
        post: () => void post(),
        refresh: () => void cash.load(),
      }),
    ),
  );

  async function post(): Promise<void> {
    if (!cash.draft || !inputsReady()) return;
    if (cash.difference !== 0) {
      approvalOpen = true;
      return;
    }
    const result = await cash.post();
    handle(result);
  }

  function handle(result: Awaited<ReturnType<CashUpState['post']>>): void {
    if (result.ok) {
      toasts.show(t('cashup.saved'), 'success');
      return;
    }
    if ('approval' in result) {
      approvalOpen = true;
    }
  }

  async function approved(token: string): Promise<void> {
    approvalOpen = false;
    const result = await cash.post(token);
    handle(result);
  }

  async function selectUser(value: string): Promise<void> {
    cash.userId = value === '' ? undefined : Number(value);
    await cash.load();
  }
</script>

<section class="cashup">
  <header>
    <div>
      <h1>{t('cashup.title')}</h1>
      <p class="muted">{t('cashup.subtitle')}</p>
    </div>
    <div class="actions">
      <button class="btn" onclick={() => void cash.load()}>
        {t('common.refresh')} <kbd>Alt+R</kbd>
      </button>
      <button class="btn btn-primary" disabled={cash.busy} onclick={() => void post()}>
        {cash.busy ? t('common.wait') : t('cashup.post')} <kbd>F5</kbd>
      </button>
    </div>
  </header>

  <div class="filters">
    <label>
      <span class="th">{t('cashup.date')}</span>
      <DateInput
        label={t('cashup.date')}
        value={cash.date}
        {businessDate}
        onchange={(v) => {
          cash.date = v;
          void cash.load();
        }}
      />
    </label>
    {#if all}
      <label>
        <span class="th">{t('cashup.user')}</span>
        <select
          class="input"
          aria-label={t('cashup.user')}
          value={cash.userId ?? ''}
          onchange={(e) => void selectUser(e.currentTarget.value)}
        >
          {#each availableUsers as u (u.id)}
            <option value={String(u.id)}>{u.code} · {u.full_name}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>

  <ErrorPanel message={cash.error} />

  {#if cash.draft}
    <div class="body">
      <div class="denoms">
        <table>
          <thead>
            <tr>
              <th>{t('cashup.denomination')}</th>
              <th class="num">{t('cashup.count')}</th>
              <th class="num">{t('cashup.amount')}</th>
            </tr>
          </thead>
          <tbody>
            {#each cash.draft.denominations as d (d.value)}
              <tr>
                <td class="mono">{formatMoney(d.value)}</td>
                <td class="num">
                  <input
                    class="input num count"
                    type="number"
                    min="0"
                    step="1"
                    aria-label={t('cashup.countFor', { value: formatMoney(d.value) })}
                    value={d.count}
                    oninput={(e) =>
                      cash.setCount(d.value, Number((e.currentTarget as HTMLInputElement).value))}
                  />
                </td>
                <td class="num mono">{formatMoney(d.value * d.count)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      <aside class="summary">
        <dl>
          <div>
            <dt>{t('cashup.expected')}</dt>
            <dd class="num">{formatMoney(cash.expected)}</dd>
          </div>
          <div>
            <dt>{t('cashup.counted')}</dt>
            <dd class="num">{formatMoney(cash.counted)}</dd>
          </div>
          <div class="diff" class:bad={cash.difference !== 0}>
            <dt>{t('cashup.difference')}</dt>
            <dd class="num">{formatMoney(cash.difference)}</dd>
          </div>
        </dl>
        <p class="flag" class:bad={cash.difference !== 0}>
          {#if cash.difference === 0}
            {t('cashup.balanced')}
          {:else if cash.difference < 0}
            {t('cashup.short')}
          {:else}
            {t('cashup.over')}
          {/if}
        </p>
        <label class="note">
          <span class="th">{t('cashup.note')}</span>
          <input
            class="input"
            placeholder={t('cashup.notesPlaceholder')}
            value={cash.draft.note}
            oninput={(e) => (cash.draft!.note = (e.currentTarget as HTMLInputElement).value)}
          />
        </label>
        {#if cash.saved}
          <p class="saved" role="status">
            {t('cashup.savedAt', { user: cash.saved.user_name })}
            {#if cash.saved.approved_by}· {t('view.approvedBy')}: {cash.saved.approved_by}{/if}
          </p>
        {/if}
      </aside>
    </div>
  {:else if cash.loading}
    <p class="muted">{t('common.loading')}</p>
  {/if}
</section>

{#if approvalOpen}
  <ApprovalDialog
    action="sales.cash_up.approve"
    actionLabel={t('approval.action.salesCashUpApprove')}
    details={`${t('cashup.difference')} ${formatMoney(cash.difference)}`}
    onapproved={(token) => void approved(token)}
    onclose={() => (approvalOpen = false)}
  />
{/if}

<style>
  .cashup {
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
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--sp-3);
  }
  .denoms {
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
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  .count {
    width: 90px;
    text-align: right;
  }
  .summary {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    width: 320px;
    flex: none;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
  }
  dl > div {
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
  .diff {
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border-strong);
    font-weight: 650;
  }
  .diff.bad dd,
  .bad {
    color: var(--danger);
  }
  .flag {
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .flag.bad {
    background: var(--danger-bg);
  }
  .note {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .saved {
    margin-top: auto;
    padding: var(--sp-2);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--success);
    font-size: var(--fs-small);
  }
</style>
