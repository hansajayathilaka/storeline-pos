<script lang="ts">
  // F16-FR-001: the chart of accounts. New accounts and changes; a control account keeps its role.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { GlAccount } from '../../lib/api/generated/GlAccount';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import ChartAccountDialog from './ChartAccountDialog.svelte';

  let { tab: _tab }: ScreenProps = $props();

  const canManage = $derived(session.can('gl.accounts.manage'));
  let rows = $state.raw<GlAccount[]>([]);
  let cursor = $state(0);
  let query = $state('');
  let includeInactive = $state(false);
  let error = $state('');
  let dialog = $state.raw<{ account?: GlAccount } | null>(null);
  let tableEl: HTMLElement | undefined = $state();

  const shown = $derived(
    rows.filter((a) => `${a.code} ${a.name}`.toLowerCase().includes(query.trim().toLowerCase())),
  );

  onMount(() => void run());

  async function run(): Promise<void> {
    try {
      const res = await api.gl.accounts({ include_inactive: includeInactive });
      rows = res.accounts;
      error = '';
    } catch (e) {
      error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  function move(delta: number): void {
    cursor = Math.max(0, Math.min(shown.length - 1, cursor + delta));
    tableEl?.querySelector<HTMLElement>(`[data-row="${cursor}"]`)?.focus();
  }

  function edit(account: GlAccount | undefined): void {
    if (account && canManage) dialog = { account };
  }

  $effect(() =>
    keys.mount('screen', [
      { keys: 'arrowdown', handler: () => move(1), legend: 'legend.move', display: '↑↓' },
      { keys: 'arrowup', handler: () => move(-1) },
      { keys: 'enter', handler: () => edit(shown[cursor]), legend: 'legend.edit' },
      {
        keys: 'insert',
        handler: () => {
          if (canManage) dialog = {};
        },
        legend: 'legend.new',
      },
      { keys: 'f5', handler: () => void run(), legend: 'legend.refresh' },
    ]),
  );
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('ledger.chart.title')}</h1>
      <p class="muted">{t('ledger.chart.subtitle')}</p>
    </div>
    <div class="tools">
      <label class="check">
        <input type="checkbox" bind:checked={includeInactive} onchange={() => void run()} />
        {t('ledger.accounts.showInactive')}
      </label>
      {#if canManage}
        <button class="btn btn-primary" onclick={() => (dialog = {})}>
          {t('ledger.chart.new')} <kbd>Ins</kbd>
        </button>
      {/if}
      <button class="btn" onclick={() => void run()}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>
  </header>

  <label class="search">
    <span class="th">{t('ledger.chart.search')}</span>
    <input class="input" bind:value={query} oninput={() => (cursor = 0)} />
  </label>
  <ErrorPanel message={error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('ledger.chart.code')}</th>
          <th>{t('ledger.chart.name')}</th>
          <th>{t('ledger.chart.type')}</th>
          <th>{t('ledger.chart.subType')}</th>
          <th>{t('ledger.chart.manual')}</th>
          <th>{t('ledger.accounts.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each shown as a, i (a.id)}
          <tr
            data-row={i}
            tabindex={i === cursor ? 0 : -1}
            class:cur={i === cursor}
            onfocus={() => (cursor = i)}
            onclick={() => edit(a)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                edit(a);
              }
            }}
          >
            <td class="mono">{a.code}</td>
            <td>{a.name}</td>
            <td>{t(`ledger.chart.type.${a.type}`)}</td>
            <td>{t(`ledger.chart.sub.${a.sub_type}`)}</td>
            <td>{a.allow_manual ? t('common.yes') : t('common.no')}</td>
            <td>{a.is_active ? t('ledger.accounts.active') : t('ledger.accounts.inactive')}</td>
          </tr>
        {:else}
          <tr><td colspan="6" class="empty">{t('ledger.chart.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

{#if dialog}
  <ChartAccountDialog
    account={dialog.account}
    onclose={() => (dialog = null)}
    onsaved={() => {
      dialog = null;
      toasts.show(t('ledger.saved'), 'success');
      void run();
    }}
  />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    padding: 16px;
  }
  header,
  .tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h1 {
    margin: 0;
  }
  .search {
    max-width: 360px;
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
</style>
