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
</script>

<Modal
  label={t('backup.integrity')}
  width={680}
  onbackdrop={close}
  bindings={[
    { keys: 'escape', handler: close, legend: 'legend.close' },
    { keys: 'f5', handler: () => void vm.runIntegrity(), legend: 'legend.run' },
  ]}
>
  <div class="dialog">
    <h2>{t('backup.integrity')}</h2>
    <p class="muted">{t('backup.integrityHint')}</p>
    {#if vm.integrity}
      <p class="result" class:ok={vm.integrity.ok} class:bad={!vm.integrity.ok}>
        {vm.integrity.ok
          ? t('backup.integrityOk')
          : t('backup.integrityProblems', { count: vm.integrity.problem_count })}
        <span class="muted mono">{formatTimestamp(vm.integrity.ran_at)}</span>
      </p>
      <table>
        <thead>
          <tr>
            <th>{t('backup.check')}</th>
            <th>{t('backup.status')}</th>
            <th>{t('backup.details')}</th>
          </tr>
        </thead>
        <tbody>
          {#each vm.integrity.checks as row (row.check)}
            <tr>
              <td class="mono">{row.check}</td>
              <td>
                <span class="pill" class:ok={row.ok} class:bad={!row.ok}>
                  {row.ok ? t('backup.ok') : t('backup.failedShort')}
                </span>
              </td>
              <td class="details">{row.problems.join('; ')}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted">{t('common.loading')}</p>
    {/if}
    <ErrorPanel message={vm.integrityError} />
    <div class="actions">
      <span class="spacer"></span>
      <button class="btn" onclick={() => void vm.runIntegrity()}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
      <button class="btn btn-primary" data-autofocus onclick={close}>
        {t('common.close')} <kbd>Esc</kbd>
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
  .result {
    margin: 0;
    font-weight: 600;
  }
  .result.ok {
    color: var(--success);
  }
  .result.bad {
    color: var(--danger);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: var(--sp-1) var(--sp-3);
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }
  .details {
    font-size: var(--fs-xs);
    overflow-wrap: anywhere;
  }
  .pill.ok {
    color: var(--success);
  }
  .pill.bad {
    color: var(--danger);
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
