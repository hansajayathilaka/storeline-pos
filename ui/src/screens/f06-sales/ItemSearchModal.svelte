<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { EquivalentHit, Item, ItemSearchHit, RefData } from '../../lib/api/types';
  import { formatMoney, formatQty } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { searchFilters, vehicleFilterOptions } from '../../lib/catalog/vehicles';
  import { moduleOn } from '../../lib/shell/modules';
  import Modal from '../../lib/components/Modal.svelte';

  interface Props {
    onpick: (item: Item, onHand?: number) => void;
    onclose: () => void;
    initialQuery?: string;
  }
  let { onpick, onclose, initialQuery = '' }: Props = $props();

  interface Row {
    id: number;
    code: string;
    description: string;
    make: string;
    vehicles: string;
    bin: string;
    on_hand: number;
    price: number;
    equivalent: boolean;
  }

  let query = $state(untrack(() => initialQuery));
  let category = $state('');
  let make = $state('');
  let vehicle = $state('');
  let inStock = $state(false);
  let refdata = $state.raw<RefData | null>(null);
  let hits = $state.raw<ItemSearchHit[]>([]);
  let index = $state(0);
  let loading = $state(false);
  let listEl: HTMLElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  const rows = $derived<Row[]>(
    hits.flatMap((h) => [
      {
        id: h.id,
        code: h.code,
        description: h.description,
        make: h.make,
        vehicles: h.vehicles,
        bin: h.bin_location,
        on_hand: h.on_hand,
        price: h.selling_price,
        equivalent: false,
      },
      ...(h.equivalents ?? []).map((e: EquivalentHit) => ({
        id: e.id,
        code: e.code,
        description: e.description,
        make: '',
        vehicles: '',
        bin: e.bin_location,
        on_hand: e.on_hand,
        price: e.selling_price,
        equivalent: true,
      })),
    ]),
  );

  $effect(() => {
    void loadRefdata();
  });

  $effect(() => {
    // Track every filter; scheduleSearch reads them when the timer fires.
    void query;
    void category;
    void make;
    void vehicle;
    void inStock;
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 150);
    return () => clearTimeout(timer);
  });

  async function loadRefdata(): Promise<void> {
    if (refdata) return;
    try {
      refdata = await api.refdata.list();
    } catch {
      refdata = null;
    }
  }

  function scheduleSearch(): void {
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 150);
  }

  async function search(): Promise<void> {
    const q = query.trim();
    if (q === '' && category === '' && make === '' && vehicle === '' && !inStock) {
      hits = [];
      return;
    }
    const mine = ++seq;
    loading = true;
    try {
      const found = await api.items.search({
        query: q,
        limit: 40,
        ...searchFilters(category, make, vehicle),
        ...(inStock ? { in_stock_only: true } : {}),
      });
      if (mine !== seq) return;
      hits = found;
      index = 0;
    } catch {
      if (mine === seq) hits = [];
    } finally {
      if (mine === seq) loading = false;
    }
  }

  async function choose(row: Row | undefined): Promise<void> {
    if (!row) return;
    try {
      const item = await api.items.get(row.id);
      onpick(item, row.on_hand);
      onclose();
    } catch {
      // keep the dialog open; the row may be stale
    }
  }

  function move(delta: number): void {
    if (rows.length === 0) return;
    index = (index + delta + rows.length) % rows.length;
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
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      move(10);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      move(-10);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void choose(rows[index]);
    }
  }
</script>

<Modal
  label={t('itemSearch.title')}
  width={880}
  top
  onbackdrop={onclose}
  bindings={[{ keys: 'escape', handler: onclose, legend: 'legend.close' }]}
>
  <div class="head">
    <h2>{t('itemSearch.title')}</h2>
    <div class="filters">
      <label>
        <span class="th">{t('itemSearch.category')}</span>
        <select class="input" bind:value={category}>
          <option value="">{t('itemSearch.all')}</option>
          {#each refdata?.categories ?? [] as c (c.id)}<option value={String(c.id)}>
              {c.name}
            </option>{/each}
        </select>
      </label>
      <label>
        <span class="th">{t('itemSearch.make')}</span>
        <select class="input" bind:value={make}>
          <option value="">{t('itemSearch.all')}</option>
          {#each refdata?.makes ?? [] as m (m.id)}<option value={String(m.id)}>
              {m.name}
            </option>{/each}
        </select>
      </label>
      {#if moduleOn('vehicles')}<label>
          <span class="th">{t('itemSearch.vehicle')}</span>
          <select class="input" bind:value={vehicle}>
            <option value="">{t('itemSearch.all')}</option>
            {#each vehicleFilterOptions(refdata, t('catalog.allModels')) as v (v.value)}
              <option value={v.value}>{v.label}</option>
            {/each}
          </select>
        </label>{/if}
      <label class="chk">
        <input type="checkbox" bind:checked={inStock} />
        {t('itemSearch.inStock')}
      </label>
    </div>
    <input
      class="input mono q"
      data-autofocus
      aria-label={t('itemSearch.query')}
      placeholder={t('itemSearch.placeholder')}
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      oninput={() => {
        index = 0;
        scheduleSearch();
      }}
      onkeydown={onquerykey}
    />
  </div>

  <div
    class="body"
    bind:this={listEl}
    role="listbox"
    aria-label={t('itemSearch.results')}
    aria-busy={loading}
  >
    {#each rows as r, i (r.equivalent ? `eq-${r.id}-${i}` : r.id)}
      <button
        class="row"
        class:sel={i === index}
        class:equiv={r.equivalent}
        role="option"
        aria-selected={i === index}
        tabindex="-1"
        onclick={() => void choose(r)}
        onmousemove={() => (index = i)}
      >
        <span class="code mono">{r.equivalent ? `↳ ${r.code}` : r.code}</span>
        <span class="desc">{r.description}</span>
        <span class="meta">{r.make}</span>
        <span class="meta">{moduleOn('vehicles') ? r.vehicles : ''}</span>
        <span class="meta mono">{r.bin}</span>
        <span class="num mono" class:neg={r.on_hand < 0}>{formatQty(r.on_hand)}</span>
        <span class="num mono price">{formatMoney(r.price)}</span>
      </button>
    {:else}
      <p class="empty">{loading ? t('common.loading') : t('itemSearch.empty')}</p>
    {/each}
  </div>
  <div class="foot">
    <span class="muted">{t('itemSearch.hint')} <kbd>↑↓</kbd> <kbd>Enter</kbd> <kbd>Esc</kbd></span>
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
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
    align-items: flex-end;
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .filters select {
    width: auto;
    min-width: 140px;
  }
  .chk {
    flex-direction: row !important;
    align-items: center;
    gap: var(--sp-2) !important;
    height: var(--input-h);
  }
  .q {
    margin-top: var(--sp-1);
  }
  .body {
    flex: 1;
    min-height: 240px;
    max-height: 440px;
    overflow-y: auto;
    padding: var(--sp-1) 0;
  }
  .row {
    display: grid;
    grid-template-columns: 150px minmax(160px, 1fr) 110px 130px 70px 64px 108px;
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
  .row.equiv {
    color: var(--text-muted);
    padding-left: 52px;
  }
  .code {
    font-size: calc(11.5px * var(--fs-scale));
  }
  .desc,
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    font-size: calc(11px * var(--fs-scale));
    color: var(--text-muted);
  }
  .price {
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
