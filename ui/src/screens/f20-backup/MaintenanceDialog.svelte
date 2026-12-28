<script lang="ts">
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import type { BackupState } from './backup.state.svelte';

  interface Props {
    vm: BackupState;
  }
  let { vm }: Props = $props();

  function close(): void {
    vm.closeDialog();
  }

  function run(): void {
    void vm.runMaintenance();
  }
</script>

<Modal
  label={t('backup.maintenance')}
  width={620}
  onbackdrop={close}
  bindings={[
    { keys: 'escape', handler: close, legend: 'legend.close' },
    { keys: 'f5', handler: run, legend: 'legend.run' },
  ]}
>
  <div class="dialog">
    <h2>{t('backup.maintenance')}</h2>
    <p class="muted">{t('backup.maintenanceHint')}</p>
    {#if vm.maintenance}
      <ol class="steps">
        {#each vm.maintenance.steps as step, i (i)}
          <li>
            <span class="pill" class:ok={step.ok} class:bad={!step.ok}>
              {step.ok ? t('backup.ok') : t('backup.failedShort')}
            </span>
            <span class="mono">{step.name}</span>
            <span class="muted">{step.detail}</span>
          </li>
        {/each}
      </ol>
      <p class="muted mono">{formatTimestamp(vm.maintenance.ran_at)}</p>
    {/if}
    <ErrorPanel message={vm.maintenanceError} />
    <div class="actions">
      <span class="spacer"></span>
      <button class="btn" onclick={close}>{t('common.close')} <kbd>Esc</kbd></button>
      <button class="btn btn-primary" data-autofocus disabled={vm.maintenanceBusy} onclick={run}>
        {vm.maintenanceBusy ? t('common.wait') : t('legend.run')} <kbd>F5</kbd>
      </button>
    </div>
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
    margin: 0;
    padding-left: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .spacer {
    flex: 1;
  }
</style>
