<script lang="ts">
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { Mechanic } from '../../lib/api/types';
  import Modal from '../../lib/components/Modal.svelte';
  import { t } from '../../lib/i18n';

  interface Props {
    onsaved: (mechanic: Mechanic) => void;
    onclose: () => void;
  }
  let { onsaved, onclose }: Props = $props();

  let code = $state('');
  let name = $state('');
  let garage = $state('');
  let mobile = $state('');
  let error = $state('');
  let busy = $state(false);
  // One id per dialog, so a retried create is not applied twice.
  const requestId = crypto.randomUUID();

  async function save(): Promise<void> {
    if (busy) return;
    if (code.trim() === '' || name.trim() === '') {
      error = t('mech.required');
      return;
    }
    busy = true;
    error = '';
    try {
      onsaved(
        await api.mechanics.create({
          client_request_id: requestId,
          code: code.trim(),
          name: name.trim(),
          ...(garage.trim() !== '' ? { garage_name: garage.trim() } : {}),
          ...(mobile.trim() !== '' ? { mobile: mobile.trim() } : {}),
        }),
      );
    } catch (e) {
      error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('mech.newTitle')}
  width={460}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'f5', handler: () => void save(), legend: 'legend.save' },
  ]}
>
  <form
    class="dialog-body"
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <h2>{t('mech.newTitle')}</h2>
    <label>
      <span class="th">{t('mech.code')}</span>
      <input class="input mono" data-autofocus placeholder="A-01" bind:value={code} />
    </label>
    <label>
      <span class="th">{t('reflist.name')}</span>
      <input class="input" bind:value={name} />
    </label>
    <label>
      <span class="th">{t('mech.garage')}</span>
      <input class="input" bind:value={garage} />
    </label>
    <label>
      <span class="th">{t('mech.mobile')}</span>
      <input class="input mono" inputmode="tel" bind:value={mobile} />
    </label>
    <p class="error" role="alert">{error}</p>
    <div class="buttons">
      <button type="button" class="btn" onclick={onclose}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button type="submit" class="btn btn-primary" disabled={busy}>
        {busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    </div>
  </form>
</Modal>

<style>
  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
</style>
