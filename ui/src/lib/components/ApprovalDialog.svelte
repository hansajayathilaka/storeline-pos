<script lang="ts">
  import { api } from '../api/client';
  import { isApiError } from '../api/transport';
  import { t } from '../i18n';
  import Modal from './Modal.svelte';

  interface Props {
    action: string;
    actionLabel: string;
    details?: string;
    /** The entity the approval is for (both or neither; required for last-cost). */
    entityType?: string;
    entityId?: number;
    onapproved: (token: string, approver: string) => void;
    onclose: () => void;
  }
  let {
    action,
    actionLabel,
    details = '',
    entityType,
    entityId,
    onapproved,
    onclose,
  }: Props = $props();

  let code = $state('');
  let secret = $state('');
  let reason = $state('');
  let error = $state('');
  let busy = $state(false);
  let codeEl: HTMLInputElement | undefined = $state();
  let secretEl: HTMLInputElement | undefined = $state();
  let reasonEl: HTMLInputElement | undefined = $state();

  async function submit(): Promise<void> {
    if (busy) return;
    if (reason.trim() === '') {
      error = t('approval.errorReason');
      reasonEl?.focus();
      return;
    }
    busy = true;
    error = '';
    try {
      const res = await api.auth.approve({
        action,
        approver_code: code.trim(),
        secret,
        reason: reason.trim(),
        ...(entityType !== undefined && entityId !== undefined
          ? { entity_type: entityType, entity_id: entityId }
          : {}),
      });
      onapproved(res.approval_token, res.approver_name);
    } catch (e) {
      error = isApiError(e) ? e.message : t('approval.errorUnknown');
      secret = '';
      secretEl?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('approval.title')}
  width={460}
  onbackdrop={onclose}
  bindings={[{ keys: 'escape', handler: onclose, legend: 'legend.cancel' }]}
>
  <div class="panel">
    <h2>{t('approval.title')}</h2>
    <p class="muted">{t('approval.why', { action: actionLabel })}</p>
    {#if details}<p class="detail mono">{details}</p>{/if}
    <label>
      <span class="th">{t('approval.approver')}</span>
      <input
        bind:this={codeEl}
        class="input mono"
        data-autofocus
        bind:value={code}
        autocomplete="off"
        spellcheck="false"
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            secretEl?.focus();
          }
        }}
      />
    </label>
    <label>
      <span class="th">{t('approval.pin')}</span>
      <input
        bind:this={secretEl}
        class="input mono"
        type="password"
        bind:value={secret}
        autocomplete="off"
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            reasonEl?.focus();
          }
        }}
      />
    </label>
    <label>
      <span class="th">{t('approval.reason')}</span>
      <input
        bind:this={reasonEl}
        class="input"
        bind:value={reason}
        autocomplete="off"
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void submit();
          }
        }}
      />
    </label>
    <p class="error" role="alert" aria-live="assertive">{error}</p>
    <div class="actions">
      <button class="btn" onclick={onclose}>{t('common.cancel')} <kbd>Esc</kbd></button>
      <button class="btn btn-primary" disabled={busy} onclick={() => void submit()}>
        {busy ? t('common.wait') : t('approval.submit')} <kbd>Enter</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .detail {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: var(--fs-small);
  }
  .error {
    min-height: 18px;
    color: var(--danger);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
