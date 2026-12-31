<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { CommissionEntry, CommissionPaymentMethod } from '../../lib/api/types';
  import { formatDate, formatMoney, formatPct } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { session } from '../../lib/session/session.svelte';
  import MechanicDialog from './MechanicDialog.svelte';
  import SchemesDialog from './SchemesDialog.svelte';
  import { mechanicKeys } from './mechanics.keys';
  import { MechanicsState } from './mechanics.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new MechanicsState(untrack(() => tab.state));
  let tableEl: HTMLElement | undefined = $state();
  let creating = $state(false);
  let editing = $state(false);
  let schemesOpen = $state(false);
  const canCreate = $derived(session.can('mechanics.manage'));

  onMount(() => {
    void vm.run();
  });

  $effect(() =>
    keys.mount(
      'screen',
      mechanicKeys({
        mode: () => vm.mode,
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
        open: () => void vm.open(),
        back: () => vm.back(),
        run: () => void vm.run(),
        create: () => (creating = canCreate),
        edit: () => (editing = canCreate),
        schemes: () => (schemesOpen = true),
        formOpen: () => vm.formOpen,
        closeForm: () => vm.closeForm(),
        openForm: (form) => void vm.openForm(form),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function statusClass(entry: CommissionEntry): string {
    return entry.status.toLowerCase();
  }

  function kindLabel(entry: CommissionEntry): string {
    const kind = entry.kind ? t(`mech.kind.${entry.kind}`) : '';
    return entry.tier_month ? `${kind} · ${entry.tier_month}` : kind;
  }

  function submitForm(e: SubmitEvent): void {
    e.preventDefault();
    if (vm.form === 'settle') void vm.submitSettle();
    else if (vm.form === 'pay') void vm.submitPay();
    else if (vm.form === 'reverse') void vm.submitReverse();
  }
</script>

{#if vm.mode === 'list'}
  <section class="page">
    <header>
      <div>
        <h1>{t('mech.title')}</h1>
        <p class="muted">{t('mech.subtitle')}</p>
      </div>
      <div class="tools">
        {#if canCreate}
          <button class="btn" onclick={() => (creating = true)}>
            {t('mech.new')} <kbd>Ins</kbd>
          </button>
        {/if}
        <button class="btn" onclick={() => (schemesOpen = true)}>
          {t('mech.schemes')} <kbd>Alt+C</kbd>
        </button>
        <button class="btn" onclick={() => void vm.run()}>
          {t('common.refresh')} <kbd>F5</kbd>
        </button>
      </div>
    </header>

    <ErrorPanel message={vm.error} />

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('mech.code')}</th>
            <th>{t('mech.name')}</th>
            <th>{t('mech.garage')}</th>
            <th>{t('mech.mobile')}</th>
            <th class="num">{t('mech.rate')}</th>
            <th class="num">{t('mech.earned')}</th>
            <th class="num">{t('mech.balance')}</th>
          </tr>
        </thead>
        <tbody bind:this={tableEl}>
          {#each vm.rows as row, i (row.mechanic.id)}
            <tr
              data-row={i}
              tabindex={i === vm.cursor ? 0 : -1}
              class:cur={i === vm.cursor}
              onfocus={() => (vm.cursor = i)}
              onclick={() => void vm.open(i)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void vm.open(i);
                }
              }}
            >
              <td class="mono">{row.mechanic.code}</td>
              <td>{row.mechanic.name}</td>
              <td>{row.mechanic.garage_name}</td>
              <td class="mono">{row.mechanic.mobile}</td>
              <td class="num">{formatPct(row.mechanic.commission_bp)}</td>
              <td class="num mono">{formatMoney(row.commission_earned)}</td>
              <td class="num mono" class:owed={row.balance_due > 0}>
                {formatMoney(row.balance_due)}
              </td>
            </tr>
          {:else}
            <tr>
              <td colspan="7" class="empty">
                {vm.loading ? t('common.loading') : t('mech.empty')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <p class="muted hint">
      <kbd>↑↓</kbd> · <kbd>Enter</kbd>
      {t('mech.openCard')} · <kbd>F5</kbd>
      {t('legend.refresh')}
    </p>
  </section>
{:else if vm.card}
  {@const card = vm.card}
  <section class="page">
    <header>
      <div>
        <h1>{card.mechanic.code} · {card.mechanic.name}</h1>
        <p class="muted">
          {card.mechanic.garage_name} · {card.mechanic.mobile} ·
          {t('mech.rate')}
          {formatPct(card.mechanic.commission_bp)}
        </p>
      </div>
      <div class="tools">
        {#if canCreate}
          <button class="btn" onclick={() => (editing = true)}>
            {t('legend.edit')} <kbd>Alt+E</kbd>
          </button>
        {/if}
        <button class="btn" onclick={() => void vm.openForm('settle')}>
          {t('mech.action.settle')} <kbd>Alt+T</kbd>
        </button>
        <button class="btn" onclick={() => void vm.openForm('pay')}>
          {t('mech.action.pay')} <kbd>Alt+P</kbd>
        </button>
        <button class="btn" onclick={() => void vm.openForm('reverse')}>
          {t('mech.action.reverse')} <kbd>Alt+V</kbd>
        </button>
        <button class="btn" onclick={() => vm.back()}>
          {t('legend.back')} <kbd>Esc</kbd>
        </button>
      </div>
    </header>

    {#if vm.form !== 'none' || vm.formError || vm.notice}
      <form class="actionbar" onsubmit={submitForm}>
        {#if vm.form === 'settle'}
          <label>
            {t('mech.settleMonth')}
            <input class="mono" bind:value={vm.settleMonth} placeholder="YYYY-MM" maxlength="7" />
          </label>
          <button class="btn primary" type="submit" disabled={vm.busy}>
            {t('mech.settle.submit')} <kbd>Enter</kbd>
          </button>
        {:else if vm.form === 'pay'}
          <label>
            {t('mech.payMethod')}
            <select
              value={vm.payMethod}
              onchange={(e) =>
                vm.setPayMethod(
                  (e.currentTarget as HTMLSelectElement).value as CommissionPaymentMethod,
                )}
            >
              <option value="CASH">{t('mech.method.CASH')}</option>
              <option value="BANK_TRANSFER">{t('mech.method.BANK_TRANSFER')}</option>
              <option value="SETOFF">{t('mech.method.SETOFF')}</option>
            </select>
          </label>
          {#if vm.payMethod === 'CASH'}
            <label>
              {t('mech.account')}
              <select bind:value={vm.payAccountId}>
                {#each vm.cashAccounts as account (account.id)}
                  <option value={account.id}>{account.name}</option>
                {/each}
              </select>
            </label>
          {:else if vm.payMethod === 'BANK_TRANSFER'}
            <label>
              {t('mech.account')}
              <select bind:value={vm.payAccountId}>
                {#each vm.bankAccounts as account (account.id)}
                  <option value={account.id}>{account.name}</option>
                {/each}
              </select>
            </label>
          {:else}
            <span class="muted small">{t('mech.setoffNote')}</span>
          {/if}
          <button class="btn primary" type="submit" disabled={vm.busy}>
            {t('mech.pay.submit')} <kbd>Enter</kbd>
          </button>
        {:else if vm.form === 'reverse'}
          <label>
            {t('mech.reason')}
            <input bind:value={vm.reverseReason} maxlength="200" />
          </label>
          <button class="btn primary" type="submit" disabled={vm.busy}>
            {t('mech.reverse.submit')} <kbd>Enter</kbd>
          </button>
        {/if}
        {#if vm.form !== 'none'}
          <button class="btn" type="button" onclick={() => vm.closeForm()}>
            {t('legend.back')} <kbd>Esc</kbd>
          </button>
        {/if}
        {#if vm.notice}<span class="notice">{vm.notice}</span>{/if}
        <ErrorPanel message={vm.formError} />
      </form>
    {/if}

    <div class="tiles">
      <div class="tile">
        <span class="th">{t('mech.attributed')}</span>
        <span class="num big">{formatMoney(card.attributed_sales)}</span>
        <span class="muted small">
          {formatDate(card.period_from)} – {formatDate(card.period_to)}
        </span>
      </div>
      <div class="tile">
        <span class="th">{t('mech.earned')}</span>
        <span class="num big">{formatMoney(card.commission_earned)}</span>
      </div>
      <div class="tile">
        <span class="th">{t('mech.paid')}</span>
        <span class="num big">{formatMoney(card.commission_paid)}</span>
      </div>
      <div class="tile">
        <span class="th">{t('mech.balance')}</span>
        <span class="num big" class:owed={card.balance_due > 0}>
          {formatMoney(card.balance_due)}
        </span>
      </div>
    </div>

    <h2 class="th section">{t('mech.entries')}</h2>
    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('mech.date')}</th>
            <th>{t('mech.source')}</th>
            <th>{t('mech.description')}</th>
            <th class="num">{t('mech.base')}</th>
            <th class="num">{t('mech.commission')}</th>
            <th>{t('mech.status')}</th>
          </tr>
        </thead>
        <tbody>
          {#each card.entries as entry (entry.id)}
            <tr>
              <td class="mono">{formatDate(entry.business_date)}</td>
              <td class="mono">{entry.source_no}</td>
              <td>{kindLabel(entry)}</td>
              <td class="num mono">{formatMoney(entry.base_amount)}</td>
              <td class="num mono">{formatMoney(entry.amount)}</td>
              <td>
                <span class="pill {statusClass(entry)}">{t(`mech.status.${entry.status}`)}</span>
              </td>
            </tr>
          {:else}
            <tr>
              <td colspan="6" class="empty">{t('mech.noEntries')}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="muted hint">{t('mech.statementNote')}</p>
  </section>
{:else}
  <p class="muted loading">{t('common.loading')}</p>
{/if}

{#if editing && vm.card}
  <MechanicDialog
    mechanic={vm.card.mechanic}
    onsaved={() => {
      editing = false;
      void vm.run();
      void vm.open();
    }}
    onclose={() => (editing = false)}
  />
{/if}

{#if schemesOpen}
  <SchemesDialog
    canEdit={session.can('commission.schemes')}
    onclose={() => (schemesOpen = false)}
  />
{/if}

{#if creating}
  <MechanicDialog
    onsaved={() => {
      creating = false;
      void vm.run();
    }}
    onclose={() => (creating = false)}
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
  .tools {
    display: flex;
    gap: var(--sp-2);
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
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tbody tr {
    cursor: pointer;
  }
  .owed {
    font-weight: 600;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .big {
    font-size: calc(22px * var(--fs-scale));
    font-weight: 650;
  }
  .small {
    font-size: var(--fs-xs);
  }
  .section {
    margin-top: var(--sp-2);
  }
  .pill.pending {
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .pill.payable {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.paid {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.reversed {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .loading {
    padding: var(--sp-6);
  }
  .actionbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .actionbar label {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .notice {
    color: var(--success);
    font-weight: 600;
  }
</style>
