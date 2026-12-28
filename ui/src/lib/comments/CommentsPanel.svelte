<script lang="ts">
  import { formatTimestamp } from '../format';
  import { t } from '../i18n';
  import { keys } from '../keyboard/manager.svelte';
  import { comments, type CommentRecord } from './comments.svelte';

  type Filter = 'OPEN' | 'RESOLVED' | 'ALL';

  const filters: { value: Filter; label: string }[] = [
    { value: 'OPEN', label: 'comments.open' },
    { value: 'RESOLVED', label: 'comments.resolved' },
    { value: 'ALL', label: 'comments.all' },
  ];

  let filter = $state<Filter>('ALL');

  const filtered = $derived(
    comments.comments.filter((c) => filter === 'ALL' || c.status === filter),
  );
  const pendingCount = $derived(comments.comments.filter((c) => c.pending).length);

  $effect(() =>
    keys.mount('dialog', [
      { keys: 'escape', handler: () => comments.closePanel(), legend: 'legend.close' },
      { keys: 'f5', handler: () => void comments.refresh(), legend: 'comments.refresh' },
    ]),
  );

  function when(iso: string): string {
    try {
      return formatTimestamp(iso);
    } catch {
      return iso;
    }
  }

  function focus(comment: CommentRecord): void {
    comments.focusComment(comment);
    comments.closePanel();
  }
</script>

<aside class="drawer" aria-label={t('comments.title')}>
  <header class="head">
    <div>
      <h2>{t('comments.title')}</h2>
      <p class="count">{t('comments.count', { count: filtered.length })}</p>
    </div>
    <div class="head-actions">
      <button type="button" class="btn" onclick={() => void comments.refresh()}>
        {t('comments.refresh')} <kbd>F5</kbd>
      </button>
      <button type="button" class="btn" onclick={() => comments.closePanel()}>
        {t('common.close')} <kbd>Esc</kbd>
      </button>
    </div>
  </header>

  <div class="filters" role="group" aria-label={t('comments.filter')}>
    {#each filters as item (item.value)}
      <button
        type="button"
        class="btn filter"
        class:active={filter === item.value}
        aria-pressed={filter === item.value}
        onclick={() => (filter = item.value)}
      >
        {t(item.label)}
      </button>
    {/each}
  </div>

  {#if comments.error}
    <p class="banner" role="alert">{comments.error}</p>
  {/if}
  {#if pendingCount > 0}
    <p class="banner warn">{t('comments.pendingBanner', { count: pendingCount })}</p>
  {/if}

  {#if comments.loading}
    <p class="muted message">{t('comments.loading')}</p>
  {:else if filtered.length === 0}
    <p class="muted message">{t('comments.empty')}</p>
  {:else}
    <ul class="list">
      {#each filtered as comment (comment.id)}
        <li class="item">
          <button type="button" class="focus" onclick={() => focus(comment)}>
            <span class="text">{comment.text}</span>
            <span class="meta">{comment.user_name || comment.user_code}</span>
            <span class="meta">{when(comment.created_at)}</span>
            <span class="meta">{t('comments.screen')}: {comment.screen}</span>
          </button>
          <div class="item-actions">
            {#if comment.pending}
              <span class="badge">{t('comments.pending')}</span>
            {/if}
            <button type="button" class="btn" onclick={() => void comments.resolve(comment)}>
              {comment.status === 'OPEN' ? t('comments.resolve') : t('comments.reopen')}
            </button>
            <button type="button" class="btn danger" onclick={() => void comments.remove(comment)}>
              {t('comments.delete')}
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</aside>

<style>
  .drawer {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: calc(var(--z-modal) - 5);
    display: flex;
    flex-direction: column;
    width: min(420px, 92vw);
    background: var(--surface);
    border-left: 1px solid var(--border-strong);
    box-shadow: var(--shadow-pop);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .count {
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .head-actions {
    display: flex;
    gap: var(--sp-2);
  }
  .filters {
    display: flex;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--border);
  }
  .filters .filter.active {
    border-color: var(--primary);
    background: var(--primary-soft);
    color: var(--primary);
    font-weight: 600;
  }
  .banner {
    margin: var(--sp-2) var(--sp-3) 0;
    padding: var(--sp-2);
    border-radius: var(--radius);
    background: var(--danger-bg);
    color: var(--danger);
    font-size: var(--fs-xs);
  }
  .banner.warn {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .message {
    padding: var(--sp-4);
    font-size: var(--fs-small);
  }
  .list {
    flex: 1;
    margin: 0;
    padding: var(--sp-2);
    overflow-y: auto;
    list-style: none;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-2);
    border-bottom: 1px solid var(--border);
  }
  .focus {
    display: grid;
    gap: 2px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .focus:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .text {
    color: var(--text);
    font-size: var(--fs-small);
    white-space: pre-wrap;
  }
  .meta {
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .item-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .badge {
    padding: 1px 6px;
    border: 1px solid var(--warning);
    border-radius: 3px;
    color: var(--warning);
    font-size: var(--fs-xs);
    font-weight: 600;
  }
  .btn {
    padding: 4px 8px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-xs);
    cursor: pointer;
  }
  .btn.danger {
    border-color: var(--danger);
    color: var(--danger);
  }
  .btn:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
</style>
