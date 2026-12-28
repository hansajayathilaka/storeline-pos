<script lang="ts">
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import Modal from '../../lib/components/Modal.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n';

  interface Props {
    onclose: () => void;
  }
  let { onclose }: Props = $props();

  let code = $state('');
  let result = $state<string | null>(null);
  let error = $state('');
  let busy = $state(false);
  let input: HTMLInputElement | undefined = $state();

  onMount(() => input?.focus());

  /** F14-FR-008: the code is read with the shop's key on the server; the key never reaches this screen. */
  async function decode(): Promise<void> {
    if (code.trim() === '') return;
    busy = true;
    error = '';
    try {
      const res = await api.labels.decode({ code: code.trim() });
      result = res.text;
    } catch (e) {
      result = null;
      error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      busy = false;
    }
  }

  function onkey(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      void decode();
    }
  }
</script>

<Modal
  label={t('labels.decodeTitle')}
  onbackdrop={onclose}
  width={420}
  bindings={[{ keys: 'escape', handler: onclose, legend: 'legend.close' }]}
>
  <form class="dialog" onsubmit={(e) => (e.preventDefault(), void decode())}>
    <p class="muted">{t('labels.decodeHint')}</p>
    <label>
      <span class="th">{t('labels.decodeCode')}</span>
      <input
        class="input mono"
        aria-label={t('labels.decodeCode')}
        bind:value={code}
        onkeydown={onkey}
        autocomplete="off"
        bind:this={input}
      />
    </label>
    <ErrorPanel message={error} />
    {#if result !== null}
      <p class="result mono" role="status" data-testid="decode-result">{result}</p>
    {/if}
    <div class="actions">
      <button type="button" class="btn" onclick={onclose}>
        {t('common.close')} <kbd>Esc</kbd>
      </button>
      <button type="submit" class="btn btn-primary" disabled={busy || code.trim() === ''}>
        {t('labels.decode')} <kbd>Enter</kbd>
      </button>
    </div>
  </form>
</Modal>

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .result {
    font-size: calc(20px * var(--fs-scale));
    font-weight: 700;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
