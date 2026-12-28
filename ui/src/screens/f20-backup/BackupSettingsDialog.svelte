<script lang="ts">
  import { untrack } from 'svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { t } from '../../lib/i18n';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import type { BackupSettings } from '../../lib/api/types';
  import type { BackupState } from './backup.state.svelte';

  interface Props {
    vm: BackupState;
    settings: BackupSettings;
  }
  let { vm, settings }: Props = $props();

  // The form starts from the saved values; the dialog is re-opened to reload them.
  const initial = untrack(() => settings);
  let autoTime = $state(initial.auto_time);
  let folder1 = $state(initial.extra_folders[0] ?? '');
  let folder2 = $state(initial.extra_folders[1] ?? '');
  let daily = $state(initial.keep_daily);
  let weekly = $state(initial.keep_weekly);
  let monthly = $state(initial.keep_monthly);
  let busy = $state(false);

  async function save(): Promise<void> {
    if (busy) return;
    busy = true;
    const ok = await vm.saveSettings({
      auto_time: autoTime.trim(),
      extra_folders: [folder1.trim(), folder2.trim()],
      keep_daily: Number(daily),
      keep_weekly: Number(weekly),
      keep_monthly: Number(monthly),
    });
    busy = false;
    if (ok) {
      vm.closeDialog();
      toasts.show(t('backup.settingsSaved'), 'success');
    }
  }
</script>

<Modal
  label={t('backup.settings')}
  width={620}
  onbackdrop={() => vm.closeDialog()}
  bindings={[
    { keys: 'escape', handler: () => vm.closeDialog(), legend: 'legend.cancel' },
    { keys: 'f5', handler: () => void save(), legend: 'legend.save' },
  ]}
>
  <div class="dialog">
    <h2>{t('backup.settings')}</h2>
    <p class="muted">{t('backup.settingsHint')}</p>
    <div class="grid">
      <label>
        <span class="th">{t('backup.autoTime')}</span>
        <input
          class="input mono"
          data-autofocus
          placeholder="13:00"
          bind:value={autoTime}
          aria-invalid={vm.settingsErrors['auto_time'] ? 'true' : undefined}
        />
        {#if vm.settingsErrors['auto_time']}
          <span class="field-error">{vm.settingsErrors['auto_time']}</span>
        {/if}
      </label>
      <div class="readonly">
        <span class="th">{t('backup.primaryFolder')}</span>
        <span class="mono path">{vm.settings?.primary_folder ?? ''}</span>
      </div>
      <label class="span2">
        <span class="th">{t('backup.extraFolder', { n: 1 })}</span>
        <input class="input mono" bind:value={folder1} placeholder="D:\\StorelineBackups" />
        {#if vm.settingsErrors['extra_folders[0]']}
          <span class="field-error">{vm.settingsErrors['extra_folders[0]']}</span>
        {/if}
      </label>
      <label class="span2">
        <span class="th">{t('backup.extraFolder', { n: 2 })}</span>
        <input class="input mono" bind:value={folder2} placeholder="" />
        {#if vm.settingsErrors['extra_folders[1]']}
          <span class="field-error">{vm.settingsErrors['extra_folders[1]']}</span>
        {/if}
      </label>
      <label>
        <span class="th">{t('backup.keepDaily')}</span>
        <input class="input mono" type="number" min="1" max="366" bind:value={daily} />
        {#if vm.settingsErrors['keep_daily']}
          <span class="field-error">{vm.settingsErrors['keep_daily']}</span>
        {/if}
      </label>
      <label>
        <span class="th">{t('backup.keepWeekly')}</span>
        <input class="input mono" type="number" min="0" max="52" bind:value={weekly} />
        {#if vm.settingsErrors['keep_weekly']}
          <span class="field-error">{vm.settingsErrors['keep_weekly']}</span>
        {/if}
      </label>
      <label>
        <span class="th">{t('backup.keepMonthly')}</span>
        <input class="input mono" type="number" min="0" max="36" bind:value={monthly} />
        {#if vm.settingsErrors['keep_monthly']}
          <span class="field-error">{vm.settingsErrors['keep_monthly']}</span>
        {/if}
      </label>
    </div>
    <p class="error" role="alert">{vm.settingsError}</p>
    <div class="actions">
      <span class="spacer"></span>
      <button class="btn" onclick={() => vm.closeDialog()}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button class="btn btn-primary" disabled={busy} onclick={() => void save()}>
        {busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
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
  }
  h2 {
    font-size: calc(18px * var(--fs-scale));
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: var(--sp-3);
  }
  label,
  .readonly {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .span2 {
    grid-column: span 2;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .field-error,
  .error {
    color: var(--danger);
    font-size: var(--fs-xs);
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
