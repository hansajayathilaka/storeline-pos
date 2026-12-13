<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { CommissionEntry } from '../../lib/api/types';
  import { formatDate, formatMoney, formatPct } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { mechanicKeys } from './mechanics.keys';
  import { MechanicsState } from './mechanics.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new MechanicsState(untrack(() => tab.state));
  let tableEl: HTMLElement | undefined = $state();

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
</script>

{#if vm.mode === 'list'}
  <section class="page">
    <header>
      <div>
        <h1>{t('mech.title')}</h1>
        <p class="muted">{t('mech.subtitle')}</p>
      </div>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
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
        <button class="btn" onclick={() => vm.back()}>
          {t('legend.back')} <kbd>Esc</kbd>
        </button>
      </div>
    </header>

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
              <td>{entry.description}</td>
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
    font-size: 22px;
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
    font-size: 22px;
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
</style>
