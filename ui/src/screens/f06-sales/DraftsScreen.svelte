<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { formatDate, formatMoney, formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import type { SavedDraft } from '../../lib/api/types';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { DraftsState } from './drafts.state.svelte';
  import { draftsKeys } from './drafts.keys';

  let { tab: _tab }: ScreenProps = $props();
  const ds = new DraftsState();
  let listEl: HTMLElement | undefined = $state();

  onMount(() => void ds.load());

  $effect(() =>
    keys.mount(
      'screen',
      draftsKeys({
        move: (d) => move(d),
        open: () => void resume(),
        refresh: () => void ds.load(),
        first: () => setCursor(0),
        last: () => setCursor(ds.drafts.length - 1),
      }),
    ),
  );

  function setCursor(i: number): void {
    if (ds.drafts.length === 0) return;
    ds.cursor = Math.max(0, Math.min(ds.drafts.length - 1, i));
    void tick().then(() =>
      listEl?.querySelector<HTMLElement>(`[data-row="${ds.cursor}"]`)?.focus(),
    );
  }

  function move(d: number): void {
    setCursor(ds.cursor + d);
  }

  async function resume(draft?: SavedDraft): Promise<void> {
    const d = draft ?? ds.drafts[ds.cursor];
    if (!d) return;
    await openScreen('sales.invoice.new', {
      id: d.draft_id,
      draft: d.draft,
      client_request_id: d.draft.draft_id,
    });
  }

  function count(d: SavedDraft): number {
    return d.draft.lines.length;
  }

  function total(d: SavedDraft): number {
    return d.draft.lines.reduce((a, l) => a + l.amount, 0);
  }
</script>

<section class="drafts">
  <header>
    <div>
      <h1>{t('drafts.title')}</h1>
      <p class="muted">{t('drafts.subtitle')}</p>
    </div>
    <button class="btn" onclick={() => void ds.load()}>{t('common.refresh')} <kbd>F5</kbd></button>
  </header>

  {#if ds.error}<p class="neg" role="alert">{ds.error}</p>{/if}

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('drafts.customer')}</th>
          <th>{t('drafts.date')}</th>
          <th class="num">{t('drafts.items')}</th>
          <th class="num">{t('drafts.value')}</th>
          <th>{t('drafts.updated')}</th>
          <th>{t('drafts.owner')}</th>
        </tr>
      </thead>
      <tbody bind:this={listEl}>
        {#each ds.drafts as d, i (d.draft_id)}
          <tr
            data-row={i}
            tabindex={i === ds.cursor ? 0 : -1}
            class:cur={i === ds.cursor}
            onfocus={() => (ds.cursor = i)}
            onclick={() => void resume(d)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void resume(d);
              }
            }}
          >
            <td>{d.draft.customer_name}</td>
            <td class="mono">{formatDate(d.draft.business_date)}</td>
            <td class="num">{count(d)}</td>
            <td class="num mono">{formatMoney(total(d))}</td>
            <td class="mono">{formatTimestamp(d.updated_at)}</td>
            <td>{d.owner_name}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="6" class="empty">
              {ds.loading ? t('common.loading') : t('drafts.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('drafts.move')} · <kbd>Enter</kbd>
    {t('legend.resume')} · <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

<style>
  .drafts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    height: 100%;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0 var(--sp-3);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tbody tr {
    cursor: pointer;
  }
  tbody tr:focus-visible {
    outline-offset: -2px;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
