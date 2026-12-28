<script lang="ts">
  import { tick } from 'svelte';
  import { api } from '../api/client';
  import Modal from '../components/Modal.svelte';
  import { t } from '../i18n';
  import { buildPaletteEntries } from './actions';
  import { openScreen } from './navigation';
  import { filterPalette, type PaletteEntry } from './palette';
  import { ui } from './ui.svelte';

  let query = $state('');
  let index = $state(0);
  let itemHits = $state.raw<PaletteEntry[]>([]);
  let listEl: HTMLElement | undefined = $state();
  const base = buildPaletteEntries();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  const results = $derived([...filterPalette(base, query), ...itemHits]);

  $effect(() => {
    // Item codes: debounced lookup through the typed client (plan §4, CommandPalette).
    const q = query.trim();
    clearTimeout(timer);
    if (q.length < 2) {
      itemHits = [];
      return;
    }
    const mine = ++seq;
    timer = setTimeout(() => {
      api.items
        .search({ query: q, limit: 5 })
        .then((hits) => {
          if (mine !== seq) return;
          itemHits = hits.map<PaletteEntry>((h) => ({
            id: `item:${h.id}`,
            label: `${h.code} · ${h.description}`,
            keywords: [],
            kind: 'item',
            hint: t('palette.itemHint'),
            run: () => void openScreen('items.card', { id: h.id }, h.code),
          }));
        })
        .catch(() => (itemHits = []));
    }, 150);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    void results.length;
    if (index >= results.length) index = Math.max(0, results.length - 1);
  });

  function move(delta: number): void {
    if (results.length === 0) return;
    index = (index + delta + results.length) % results.length;
    void tick().then(() =>
      listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' }),
    );
  }

  function run(entry: PaletteEntry | undefined): void {
    if (!entry) return;
    ui.palette = false;
    entry.run();
  }
</script>

<Modal
  label={t('palette.title')}
  width={620}
  top
  onbackdrop={() => (ui.palette = false)}
  bindings={[
    {
      keys: 'arrowdown',
      handler: () => move(1),
      legend: 'legend.move',
      display: '↑↓',
      allowInInput: true,
    },
    { keys: 'arrowup', handler: () => move(-1), allowInInput: true },
    { keys: 'pagedown', handler: () => move(6), allowInInput: true },
    { keys: 'pageup', handler: () => move(-6), allowInInput: true },
    { keys: 'enter', handler: () => run(results[index]), legend: 'legend.run', allowInInput: true },
    {
      keys: ['escape', 'ctrl+k'],
      handler: () => void (ui.palette = false),
      legend: 'legend.close',
    },
  ]}
>
  <div class="box">
    <input
      class="q"
      data-autofocus
      type="text"
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant={results[index] ? `pal-${index}` : undefined}
      placeholder={t('palette.placeholder')}
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      oninput={() => (index = 0)}
    />
    <ul id="palette-list" bind:this={listEl} role="listbox" aria-label={t('palette.title')}>
      {#each results as r, i (r.id)}
        <li
          id="pal-{i}"
          role="option"
          aria-selected={i === index}
          class:sel={i === index}
          class:sep={r.kind === 'item' && results[i - 1]?.kind !== 'item'}
        >
          <button tabindex="-1" onclick={() => run(r)} onmousemove={() => (index = i)}>
            <span class="kind {r.kind}">{t(`palette.kind.${r.kind}`)}</span>
            <span class="label" class:mono={r.kind === 'item'}>{r.label}</span>
            {#if r.hint}<span class="hint">{r.hint}</span>{/if}
            {#if r.shortcut}<kbd>{r.shortcut}</kbd>{/if}
          </button>
        </li>
      {:else}
        <li class="empty" role="presentation">{t('palette.empty')}</li>
      {/each}
    </ul>
  </div>
</Modal>

<style>
  .box {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .q {
    height: 48px;
    padding: 0 var(--sp-5);
    border: 0;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    font-size: calc(17px * var(--fs-scale));
    outline: none;
  }
  .q:focus-visible {
    outline: none;
    box-shadow: inset 0 -3px 0 var(--focus);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--sp-1) 0;
    max-height: min(420px, 55vh);
    overflow-y: auto;
  }
  li button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-height: 36px;
    padding: 0 var(--sp-5);
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  li.sel button {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  li.sep {
    border-top: 1px solid var(--border);
    margin-top: var(--sp-1);
    padding-top: var(--sp-1);
  }
  .kind {
    flex: none;
    width: 58px;
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .kind.action {
    color: var(--info);
  }
  .label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
  .empty {
    padding: var(--sp-5);
    color: var(--text-muted);
    text-align: center;
  }
</style>
