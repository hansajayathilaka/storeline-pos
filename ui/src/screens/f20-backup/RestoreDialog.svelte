<script lang="ts">
  import { onMount } from 'svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import type { BackupState } from './backup.state.svelte';

  interface Props {
    vm: BackupState;
    id: number;
    fileName: string;
  }
  let { vm, id, fileName }: Props = $props();

  // Step 1 manifest and test restore, 2 safety note, 3 confirm, 4 requested.
  onMount(() => {
    void vm.loadManifest(id);
    void vm.testRestore(id);
  });

  function next(): void {
    vm.nextRestoreStep();
  }

  async function confirm(): Promise<void> {
    if (vm.restoreStep !== 3) return;
    await vm.restore(id);
    toasts.show(t('backup.restoreRequested'), 'success');
  }

  function close(): void {
    vm.closeDialog();
  }

  const bindings = $derived(
    vm.restoreStep === 1
      ? [
          { keys: 'escape', handler: close, legend: 'legend.cancel' },
          { keys: 'alt+t', handler: () => void vm.testRestore(id), legend: 'legend.testRestore' },
          { keys: 'f5', handler: next, legend: 'legend.next' },
        ]
      : vm.restoreStep === 2
        ? [
            { keys: 'escape', handler: close, legend: 'legend.cancel' },
            { keys: 'f5', handler: next, legend: 'legend.next' },
          ]
        : vm.restoreStep === 3
          ? [
              { keys: 'escape', handler: close, legend: 'legend.cancel' },
              { keys: 'y', handler: () => void confirm(), legend: 'legend.yes' },
              { keys: 'n', handler: close, legend: 'legend.no' },
            ]
          : [{ keys: ['escape', 'enter'], handler: close, legend: 'legend.close' }],
  );

  const manifest = $derived(vm.manifest);
  const test = $derived(vm.testResult);
</script>

<Modal label={t('backup.restore')} width={680} onbackdrop={close} {bindings}>
  <div class="dialog">
    <h2>{t('backup.restore')}</h2>
    <ol class="steps" aria-label={t('backup.restoreSteps')}>
      <li class:current={vm.restoreStep === 1}>{t('backup.stepManifest')}</li>
      <li class:current={vm.restoreStep === 2}>{t('backup.stepSafety')}</li>
      <li class:current={vm.restoreStep === 3}>{t('backup.stepConfirm')}</li>
    </ol>

    {#if vm.restoreStep === 1}
      <p class="mono file">{fileName}</p>
      {#if manifest}
        <dl class="facts">
          <dt>{t('backup.createdAt')}</dt>
          <dd class="mono">{formatTimestamp(manifest.created_at)}</dd>
          <dt>{t('backup.appVersion')}</dt>
          <dd class="mono">{manifest.app_version || '—'}</dd>
          <dt>{t('backup.schemaVersion')}</dt>
          <dd class="mono">{manifest.schema_version}</dd>
          <dt>{t('backup.sha256')}</dt>
          <dd class="mono sha">{manifest.sha256 ?? '—'}</dd>
          <dt>{t('backup.integrityCheck')}</dt>
          <dd class="mono">{manifest.integrity_check}</dd>
        </dl>
        <table class="counts">
          <thead>
            <tr>
              <th>{t('backup.table')}</th>
              <th class="num">{t('backup.rows')}</th>
            </tr>
          </thead>
          <tbody>
            {#each manifest.row_counts as row (row.table)}
              <tr>
                <td class="mono">{row.table}</td>
                <td class="num mono">{row.count}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class="muted">{vm.manifestError || t('common.loading')}</p>
      {/if}

      <div class="test" class:ok={test?.ok} class:bad={test && !test.ok}>
        {#if vm.testBusy}
          <p>{t('backup.testRunning')}</p>
        {:else if test}
          <p>{test.ok ? t('backup.testOk') : t('backup.testProblems')}</p>
          {#each test.problems as problem, i (i)}
            <p class="problem">{problem}</p>
          {/each}
          {#each test.row_count_mismatches as mismatch, i (i)}
            <p class="problem">{mismatch}</p>
          {/each}
        {:else}
          <p class="muted">{t('backup.testNotRun')}</p>
        {/if}
      </div>
      <ErrorPanel message={vm.testError} />
      <p class="muted tiny">{t('backup.testReadOnly')}</p>
      <div class="actions">
        <button class="btn" disabled={vm.testBusy} onclick={() => void vm.testRestore(id)}>
          {t('backup.testRestore')} <kbd>Alt+T</kbd>
        </button>
        <span class="spacer"></span>
        <button class="btn" onclick={close}>{t('common.cancel')} <kbd>Esc</kbd></button>
        <button
          class="btn btn-primary"
          data-autofocus
          disabled={!vm.testResult?.ok || vm.testBusy}
          onclick={() => next()}
        >
          {t('legend.next')} <kbd>F5</kbd>
        </button>
      </div>
    {:else if vm.restoreStep === 2}
      <div class="note">
        <p><strong>{t('backup.safetyTitle')}</strong></p>
        <p>{t('backup.safetyBody')}</p>
        <p>{t('backup.restartBody')}</p>
      </div>
      <div class="actions">
        <span class="spacer"></span>
        <button class="btn" onclick={close}>{t('common.cancel')} <kbd>Esc</kbd></button>
        <button class="btn btn-primary" data-autofocus onclick={() => next()}>
          {t('legend.next')} <kbd>F5</kbd>
        </button>
      </div>
    {:else if vm.restoreStep === 3}
      <div class="note warn">
        <p><strong>{t('backup.confirmTitle', { file: fileName })}</strong></p>
        <p>{t('backup.confirmBody')}</p>
      </div>
      <ErrorPanel message={vm.restoreError} />
      <div class="actions">
        <span class="spacer"></span>
        <button class="btn" data-autofocus onclick={close}><kbd>N</kbd> {t('common.no')}</button>
        <button class="btn btn-primary" disabled={vm.restoreBusy} onclick={() => void confirm()}>
          <kbd>Y</kbd>
          {vm.restoreBusy ? t('common.wait') : t('common.yes')}
        </button>
      </div>
    {:else}
      <div class="note">
        <p>{vm.restoreResult?.message ?? t('backup.restoreRequested')}</p>
        {#if vm.restoreResult}
          <p class="muted mono">
            {t('backup.safetyFile', { file: vm.restoreResult.safety.file_name ?? '' })}
          </p>
        {/if}
        <p><strong>{t('backup.restartNow')}</strong></p>
      </div>
      <div class="actions">
        <span class="spacer"></span>
        <button class="btn btn-primary" data-autofocus onclick={close}>
          {t('common.close')} <kbd>Enter</kbd>
        </button>
      </div>
    {/if}
  </div>
</Modal>

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-5);
    max-height: 90vh;
    overflow: auto;
  }
  h2 {
    font-size: calc(18px * var(--fs-scale));
  }
  .steps {
    display: flex;
    gap: var(--sp-2);
    list-style: none;
    padding: 0;
    margin: 0;
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
  .steps li {
    padding: 2px var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .steps li.current {
    color: var(--text);
    border-color: var(--focus);
  }
  .file {
    margin: 0;
  }
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-1) var(--sp-3);
    margin: 0;
  }
  .facts dt {
    color: var(--text-muted);
  }
  .facts dd {
    margin: 0;
  }
  .sha {
    overflow-wrap: anywhere;
    font-size: var(--fs-xs);
  }
  .counts {
    border-collapse: collapse;
    max-height: 160px;
    overflow: auto;
    display: block;
  }
  .counts th,
  .counts td {
    padding: 2px var(--sp-3);
    border-bottom: 1px solid var(--border);
    text-align: left;
  }
  .test {
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .test.ok {
    border-color: var(--success);
  }
  .test.bad {
    border-color: var(--danger);
  }
  .test p {
    margin: 0;
  }
  .problem {
    color: var(--danger);
    font-size: var(--fs-xs);
  }
  .note {
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .note.warn {
    border-color: var(--warning);
  }
  .note p {
    margin: 0 0 var(--sp-2);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .spacer {
    flex: 1;
  }
  .tiny {
    font-size: var(--fs-xs);
    margin: 0;
  }
</style>
