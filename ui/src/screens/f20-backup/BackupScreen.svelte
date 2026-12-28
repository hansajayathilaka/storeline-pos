<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { session } from '../../lib/session/session.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import BackupSettingsDialog from './BackupSettingsDialog.svelte';
  import IntegrityDialog from './IntegrityDialog.svelte';
  import MaintenanceDialog from './MaintenanceDialog.svelte';
  import RestoreDialog from './RestoreDialog.svelte';
  import { backupKeys } from './backup.keys';
  import { BackupState } from './backup.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new BackupState(untrack(() => tab.state));
  let tableEl: HTMLElement | undefined = $state();

  // Permissions are enforced by the services; these only decide what the screen offers.
  const canRun = $derived(session.can('backup.run'));
  const canRestore = $derived(session.can('backup.restore'));
  const canSettings = $derived(session.can('settings.*'));
  const canIntegrity = $derived(session.can('integrity.run'));
  const canMaintenance = $derived(session.can('maintenance.run'));

  onMount(() => {
    void vm.run();
  });

  /** Runs `action` only when the signed-in user may use it; the key is consumed either way. */
  function allowed(granted: boolean, action: () => void): () => boolean {
    return () => {
      if (granted && vm.dialog === 'none') action();
      return true;
    };
  }

  $effect(() =>
    keys.mount(
      'screen',
      backupKeys({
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
        backupNow: allowed(canRun && !vm.restorePending, () => void backupNow()),
        verify: allowed(canRun, () => void verify()),
        settings: allowed(canSettings, () => void vm.openSettings()),
        integrity: allowed(canIntegrity, () => void vm.openIntegrity()),
        maintenance: allowed(canMaintenance, () => vm.openMaintenance()),
        testRestore: allowed(canRestore && !!vm.current(), () => openRestore()),
        restore: allowed(canRestore && !!vm.current(), () => openRestore()),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  async function backupNow(): Promise<void> {
    if (await vm.backupNow()) toasts.show(t('backup.done'), 'success');
  }

  async function verify(): Promise<void> {
    if (await vm.verify()) toasts.show(t('backup.verifiedToast'), 'success');
  }

  function openRestore(): void {
    vm.openRestore();
  }

  function sizeMb(bytes: number): string {
    return `${(bytes / 1_000_000).toFixed(1)} MB`;
  }

  const current = $derived(vm.current());
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('backup.title')}</h1>
      <p class="muted">{t('backup.subtitle')}</p>
    </div>
    <div class="tools">
      {#if canRun}
        <button
          class="btn btn-primary"
          disabled={vm.running || vm.restorePending}
          onclick={() => void backupNow()}
        >
          {vm.running ? t('backup.running') : t('backup.now')} <kbd>F6</kbd>
        </button>
        <button class="btn" disabled={!current} onclick={() => void verify()}>
          {t('backup.verify')} <kbd>F7</kbd>
        </button>
      {/if}
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
      {#if canSettings}
        <button class="btn" onclick={() => void vm.openSettings()}>
          {t('backup.settings')} <kbd>F8</kbd>
        </button>
      {/if}
      {#if canIntegrity}
        <button class="btn" onclick={() => void vm.openIntegrity()}>
          {t('backup.integrity')} <kbd>F9</kbd>
        </button>
      {/if}
      {#if canMaintenance}
        <button class="btn" onclick={() => vm.openMaintenance()}>
          {t('backup.maintenance')} <kbd>F11</kbd>
        </button>
      {/if}
    </div>
  </header>

  {#if vm.running}
    <div
      class="progress"
      role="progressbar"
      aria-valuenow={vm.progress}
      aria-valuemin="0"
      aria-valuemax="100"
    >
      <span class="bar" style="width: {vm.progress}%"></span>
      <span class="label">{t('backup.progress', { percent: vm.progress })}</span>
    </div>
  {/if}

  {#if vm.restorePending}
    <p class="banner" role="status">{t('backup.restorePending')}</p>
  {/if}
  {#each vm.warnings as warning, i (i)}
    <p class="warning">{warning}</p>
  {/each}
  <ErrorPanel message={vm.error || vm.settingsError} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('backup.finished')}</th>
          <th>{t('backup.kind')}</th>
          <th>{t('backup.file')}</th>
          <th class="num">{t('backup.size')}</th>
          <th>{t('backup.verified')}</th>
          <th>{t('backup.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each vm.rows as row, i (row.id)}
          <tr
            data-row={i}
            tabindex={i === vm.cursor ? 0 : -1}
            class:cur={i === vm.cursor}
            onfocus={() => (vm.cursor = i)}
            onclick={() => (vm.cursor = i)}
          >
            <td class="mono">{formatTimestamp(row.finished_at)}</td>
            <td>{t(`backup.kind.${row.kind}`)}</td>
            <td class="mono" title={row.error ?? ''}>
              {row.file_name ?? `backup-${row.id}.bmbak`}
            </td>
            <td class="num mono">{sizeMb(row.size_bytes)}</td>
            <td>
              <span class="pill" class:ok={row.verified} class:warn={!row.verified}>
                {row.verified ? t('backup.verifiedYes') : t('backup.verifiedNo')}
              </span>
            </td>
            <td>
              <span class="pill" class:ok={row.ok} class:bad={!row.ok}>
                {row.ok ? t('backup.ok') : t('backup.failedShort')}
              </span>
              {#if row.pruned}<span class="muted small">{t('backup.pruned')}</span>{/if}
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="6" class="empty">
              {vm.loading ? t('common.loading') : t('backup.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <section class="restore">
    <div class="restore-text">
      <h2 class="th">{t('backup.restore')}</h2>
      <p class="muted">
        {canRestore ? t('backup.restoreHint') : t('backup.restoreOwnerOnly')}
      </p>
    </div>
    {#if canRestore}
      <button class="btn" disabled={!current} onclick={() => openRestore()}>
        {t('backup.testRestore')} <kbd>Alt+T</kbd>
      </button>
      <button
        class="btn danger"
        disabled={!current || vm.restorePending}
        onclick={() => openRestore()}
      >
        {t('backup.restoreNow')} <kbd>Alt+R</kbd>
      </button>
    {/if}
  </section>

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>F6</kbd>
    {t('legend.backupNow')} · <kbd>F7</kbd>
    {t('legend.verify')}
    {#if canRestore}· <kbd>Alt+R</kbd> {t('legend.restore')}{/if}
  </p>
</section>

{#if vm.dialog === 'settings' && vm.settings}
  <BackupSettingsDialog {vm} settings={vm.settings} />
{:else if vm.dialog === 'integrity'}
  <IntegrityDialog {vm} />
{:else if vm.dialog === 'maintenance'}
  <MaintenanceDialog {vm} />
{:else if vm.dialog === 'restore' && current}
  <RestoreDialog
    {vm}
    id={current.id}
    fileName={current.file_name ?? `backup-${current.id}.bmbak`}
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
    flex-wrap: wrap;
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    justify-content: flex-end;
  }
  .progress {
    position: relative;
    height: 22px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    overflow: hidden;
  }
  .bar {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--primary);
    transition: width 0.1s linear;
  }
  .label {
    position: relative;
    display: block;
    line-height: 22px;
    text-align: center;
    font-size: var(--fs-xs);
    color: var(--text);
  }
  .banner,
  .warning {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
  }
  .banner {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .warning {
    background: var(--warning-bg);
    color: var(--warning);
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
  .pill.ok {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.warn {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.bad {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .small {
    font-size: var(--fs-xs);
    margin-left: var(--sp-2);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .restore {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
  }
  .restore-text {
    flex: 1 1 280px;
  }
  .restore-text h2 {
    margin: 0;
  }
  .restore-text p {
    margin: 0;
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
