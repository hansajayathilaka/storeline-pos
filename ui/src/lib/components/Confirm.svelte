<script lang="ts">
  import { t } from '../i18n';
  import Modal from './Modal.svelte';
  import { ui } from '../shell/ui.svelte';

  const req = $derived(ui.confirmRequest);
  // Starts on the safe default of each question; Left/Right flip it.
  let yesFocused = $derived(req?.defaultYes ?? false);

  function answer(yes: boolean): void {
    req?.resolve(yes);
  }
</script>

{#if req}
  <Modal
    label={req.title}
    width={420}
    bindings={[
      { keys: 'y', handler: () => answer(true), legend: 'legend.yes' },
      { keys: 'n', handler: () => answer(false), legend: 'legend.no' },
      { keys: 'escape', handler: () => answer(false), legend: 'legend.cancel' },
      {
        keys: ['arrowleft', 'arrowright'],
        handler: () => void (yesFocused = !yesFocused),
        display: '←→',
      },
      { keys: 'enter', handler: () => answer(yesFocused), legend: 'legend.choose' },
    ]}
  >
    <div class="body">
      <h2>{req.title}</h2>
      <p>{req.message}</p>
    </div>
    <div class="actions">
      <button
        class="btn"
        class:btn-primary={yesFocused}
        data-autofocus={yesFocused ? '' : undefined}
        onclick={() => answer(true)}
      >
        <kbd>Y</kbd>
        {t('common.yes')}
      </button>
      <button
        class="btn"
        class:btn-primary={!yesFocused}
        data-autofocus={!yesFocused ? '' : undefined}
        onclick={() => answer(false)}
      >
        <kbd>N</kbd>
        {t('common.no')}
      </button>
    </div>
  </Modal>
{/if}

<style>
  .body {
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
    margin-bottom: var(--sp-2);
  }
  p {
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-5);
    background: var(--surface-2);
    border-top: 1px solid var(--border);
  }
</style>
