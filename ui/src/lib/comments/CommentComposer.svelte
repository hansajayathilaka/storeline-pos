<script lang="ts">
  import { onMount } from 'svelte';
  import { prototypeTools } from '../api/client';
  import { t } from '../i18n';
  import { keys } from '../keyboard/manager.svelte';
  import { comments, type ComposerContext } from './comments.svelte';

  interface Props {
    context: ComposerContext;
  }
  let { context }: Props = $props();

  const WIDTH = 340;
  const HEIGHT = 230;

  let text = $state('');
  let area = $state<HTMLTextAreaElement | undefined>();

  const vw = $derived(context.viewport_w > 0 ? context.viewport_w : window.innerWidth);
  const vh = $derived(context.viewport_h > 0 ? context.viewport_h : window.innerHeight);
  const left = $derived(Math.max(8, Math.min(context.x + 8, vw - WIDTH - 8)));
  const top = $derived(Math.max(8, Math.min(context.y + 8, vh - HEIGHT - 8)));

  function save(): void {
    if (!text.trim()) return;
    void comments.add(text);
  }

  $effect(() =>
    keys.mount('dialog', [
      { keys: 'escape', handler: () => comments.cancelComposer(), legend: 'legend.cancel' },
      { keys: 'ctrl+enter', handler: save, legend: 'comments.save' },
    ]),
  );

  onMount(() => area?.focus());
</script>

<div
  class="composer"
  role="dialog"
  aria-label={t('comments.composerTitle')}
  tabindex="-1"
  style="left: {left}px; top: {top}px; width: min({WIDTH}px, calc(100vw - 16px));"
>
  <h2>{t('comments.composerTitle')}</h2>
  <p class="context">
    <span>{t('comments.screen')}: {context.screen}</span>
    <span>{t('comments.tab')}: {context.tab_title}</span>
  </p>
  {#if context.element_text}
    <p class="element" title={context.element_text}>
      {t('comments.element')}: {context.element_text}
    </p>
  {/if}
  {#if !prototypeTools}<p class="hint">{t('comments.privacy')}</p>{/if}
  <textarea
    bind:this={area}
    bind:value={text}
    rows={4}
    maxlength={5000}
    aria-label={t('comments.placeholder')}
    placeholder={t('comments.placeholder')}></textarea>
  <div class="actions">
    <span class="hint">{t('comments.composerHint')}</span>
    <button type="button" class="btn" onclick={() => comments.cancelComposer()}>
      {t('common.cancel')}
    </button>
    <button type="button" class="btn primary" disabled={!text.trim()} onclick={save}>
      {t('comments.save')}
    </button>
  </div>
</div>

<style>
  .composer {
    position: fixed;
    z-index: var(--z-modal);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    box-shadow: var(--shadow-pop);
    max-height: calc(100vh - 16px);
    overflow-y: auto;
  }
  h2 {
    font-size: calc(15px * var(--fs-scale));
  }
  .context {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .element {
    overflow: hidden;
    padding: var(--sp-1) var(--sp-2);
    background: var(--surface-2);
    border-radius: var(--radius);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  textarea {
    width: 100%;
    min-height: 72px;
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font: inherit;
    resize: vertical;
  }
  textarea:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .hint {
    flex: 1;
    min-width: 0;
    color: var(--text-faint);
    font-size: var(--fs-xs);
  }
  .btn {
    padding: 5px 10px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-small);
    cursor: pointer;
  }
  .btn.primary {
    border-color: var(--primary);
    background: var(--primary);
    color: var(--primary-contrast);
    font-weight: 600;
  }
  .btn:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .btn:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
</style>
