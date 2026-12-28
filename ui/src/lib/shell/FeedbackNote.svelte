<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { t } from '../i18n';
  import { addFeedback } from './feedback.svelte';
  import { tabs } from './tabs.svelte';
  import { toasts } from './toasts.svelte';
  import { ui } from './ui.svelte';

  let text = $state('');

  function save(): void {
    if (text.trim() === '') return;
    addFeedback(text);
    toasts.show(t('feedback.saved'), 'success');
    ui.feedback = false;
  }
</script>

<Modal
  label={t('feedback.title')}
  width={520}
  onbackdrop={() => (ui.feedback = false)}
  bindings={[
    { keys: ['ctrl+enter', 'f5'], handler: save, legend: 'legend.save', allowInInput: true },
    { keys: 'escape', handler: () => void (ui.feedback = false), legend: 'legend.close' },
  ]}
>
  <div class="panel">
    <h2>{t('feedback.title')}</h2>
    <p class="muted">{t('feedback.about', { screen: tabs.active?.title ?? '' })}</p>
    <textarea
      class="input"
      data-autofocus
      rows="6"
      bind:value={text}
      placeholder={t('feedback.placeholder')}
      aria-label={t('feedback.title')}></textarea>
    <div class="actions">
      <button class="btn" onclick={() => (ui.feedback = false)}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button class="btn btn-primary" onclick={save}>
        {t('common.save')} <kbd>Ctrl+Enter</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  textarea {
    height: auto;
    padding: var(--sp-2);
    resize: vertical;
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
    justify-content: flex-end;
  }
</style>
