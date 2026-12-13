<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { backupKeys } from './backup.keys';
  import { BackupState } from './backup.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new BackupState(untrack(() => tab.state));
  let tableEl: HTMLElement | undefined = $state();

  onMount(() => {
    void vm.run();
  });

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
        backupNow: () => void backupNow(),
        verify: () => void verify(),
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

  function sizeMb(bytes: number): string {
    return `${(bytes / 1_000_000).toFixed(1)} MB`;
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('backup.title')}</h1>
      <p class="muted">{t('backup.subtitle')}</p>
    </div>
    <div class="tools">
      <button class="btn btn-primary" disabled={vm.running} onclick={() => void backupNow()}>
        {vm.running ? t('backup.running') : t('backup.now')} <kbd>F6</kbd>
      </button>
      <button class="btn" disabled={!vm.current()} onclick={() => void verify()}>
        {t('backup.verify')} <kbd>F7</kbd>
      </button>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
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

  {#if vm.warning}<p class="warning">{vm.warning}</p>{/if}
  <ErrorPanel message={vm.error} />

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
            <td class="mono">{row.file_name ?? `backup-${row.id}.bmbak`}</td>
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
    <h2 class="th">{t('backup.restore')}</h2>
    <p class="muted">{t('backup.restoreDisabled')}</p>
    <button class="btn" disabled>{t('backup.restoreNow')}</button>
  </section>

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>F6</kbd>
    {t('legend.backupNow')} · <kbd>F7</kbd>
    {t('legend.verify')}
  </p>
</section>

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
    flex-wrap: wrap;
    gap: var(--sp-2);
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
  .warning {
    padding: var(--sp-2) var(--sp-3);
    background: var(--warning-bg);
    color: var(--warning);
    border-radius: var(--radius);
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
  .restore h2 {
    width: 100%;
  }
  .restore .btn {
    margin-left: auto;
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
