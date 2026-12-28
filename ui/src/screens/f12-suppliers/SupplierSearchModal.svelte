<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Supplier } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import Modal from '../../lib/components/Modal.svelte';

  interface Props {
    onpick: (supplier: Supplier) => void;
    onclose: () => void;
    initialQuery?: string;
  }
  let { onpick, onclose, initialQuery = '' }: Props = $props();

  let query = $state(untrack(() => initialQuery));
  let hits = $state.raw<Supplier[]>([]);
  let index = $state(0);
  let loading = $state(false);
  let listEl: HTMLElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  $effect(() => {
    void query;
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 150);
    return () => clearTimeout(timer);
  });

  async function search(): Promise<void> {
    const mine = ++seq;
    loading = true;
    try {
      const found = await api.suppliers.search({ query: query.trim(), limit: 30 });
      if (mine !== seq) return;
      hits = found;
      index = 0;
    } catch {
      if (mine === seq) hits = [];
    } finally {
      if (mine === seq) loading = false;
    }
  }

  function choose(s: Supplier | undefined): void {
    if (!s) return;
    onpick(s);
    onclose();
  }

  function move(delta: number): void {
    if (hits.length === 0) return;
    index = (index + delta + hits.length) % hits.length;
    void tick().then(() =>
      listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' }),
    );
  }

  function onquerykey(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      move(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      move(-1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      choose(hits[index]);
    }
  }
</script>

<Modal
  label={t('supplierSearch.title')}
  width={720}
  top
  onbackdrop={onclose}
  bindings={[{ keys: 'escape', handler: onclose, legend: 'legend.close' }]}
>
  <div class="head">
    <h2>{t('supplierSearch.title')}</h2>
    <input
      class="input mono"
      data-autofocus
      aria-label={t('supplierSearch.query')}
      placeholder={t('supplierSearch.placeholder')}
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      oninput={() => (index = 0)}
      onkeydown={onquerykey}
    />
  </div>
  <div
    class="body"
    bind:this={listEl}
    role="listbox"
    aria-label={t('supplierSearch.results')}
    aria-busy={loading}
  >
    {#each hits as s, i (s.id)}
      <button
        class="row"
        class:sel={i === index}
        role="option"
        aria-selected={i === index}
        tabindex="-1"
        onclick={() => choose(s)}
        onmousemove={() => (index = i)}
      >
        <span class="code mono">{s.code}</span>
        <span class="name">{s.name}</span>
        <span class="meta">{s.city}</span>
        <span class="meta mono">{s.mobile}</span>
        <span class="meta num">{s.terms_days} {t('supplierSearch.days')}</span>
        <span class="num mono" class:owed={s.balance > 0}>{formatMoney(s.balance)}</span>
      </button>
    {:else}
      <p class="empty">{loading ? t('common.loading') : t('supplierSearch.empty')}</p>
    {/each}
  </div>
  <div class="foot">
    <span class="muted"><kbd>↑↓</kbd> <kbd>Enter</kbd> · <kbd>Esc</kbd></span>
  </div>
</Modal>

<style>
  .head {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .body {
    flex: 1;
    min-height: 200px;
    max-height: 400px;
    overflow-y: auto;
    padding: var(--sp-1) 0;
  }
  .row {
    display: grid;
    grid-template-columns: 64px minmax(160px, 1fr) 100px 120px 70px 110px;
    gap: var(--sp-2);
    align-items: center;
    width: 100%;
    min-height: 30px;
    padding: 2px var(--sp-4);
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-size: var(--fs-small);
  }
  .row.sel {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .code {
    font-size: calc(11.5px * var(--fs-scale));
  }
  .name,
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    font-size: calc(11px * var(--fs-scale));
    color: var(--text-muted);
  }
  .owed {
    color: var(--text);
    font-weight: 600;
  }
  .empty {
    padding: var(--sp-6);
    text-align: center;
    color: var(--text-muted);
  }
  .foot {
    padding: var(--sp-2) var(--sp-4);
    border-top: 1px solid var(--border);
    background: var(--surface-2);
    font-size: var(--fs-xs);
  }
</style>
