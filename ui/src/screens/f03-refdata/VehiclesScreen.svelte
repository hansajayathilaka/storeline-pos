<script lang="ts">
  import { onMount } from 'svelte';
  import type { RefListEntry } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import RefEntryDialog from './RefEntryDialog.svelte';
  import RefMergeDialog from './RefMergeDialog.svelte';
  import RefPage from './RefPage.svelte';
  import RefTable, { type RefColumn } from './RefTable.svelte';
  import { refKeys } from './refdata.keys';
  import { RefList } from './refdata.state.svelte';

  let { tab }: ScreenProps = $props();
  const titleKey = $derived(`screen.${tab.screen.slice('refdata.'.length)}`);

  const brandList = new RefList('VEHICLE_BRAND');
  const modelList = new RefList('VEHICLE_MODEL');

  let query = $state('');
  let showInactive = $state(false);
  let side = $state<'left' | 'right'>('left');
  /** Row in the brand pane; 0 is "All brands". */
  let brandCursor = $state(0);
  let modelCursor = $state(0);
  let searchEl: HTMLInputElement | undefined = $state();
  let brandTable: { focus: () => Promise<void> } | undefined = $state();
  let modelTable: { focus: () => Promise<void> } | undefined = $state();
  let editing = $state.raw<{ list: RefList; entry: RefListEntry | null } | null>(null);
  let merging = $state.raw<{ list: RefList; entry: RefListEntry } | null>(null);

  const matches = (text: string): boolean =>
    text.toLowerCase().includes(query.trim().toLowerCase());
  const shown = (e: RefListEntry): boolean => showInactive || e.is_active;

  const brands = $derived(
    brandList.entries.filter(
      (b) =>
        shown(b) &&
        (matches(b.name) ||
          modelList.entries.some((m) => m.brand_id === b.id && matches(`${b.name} ${m.name}`))),
    ),
  );
  // A filter can leave a cursor past the end.
  const brandAt = $derived(Math.min(brandCursor, brands.length));
  const brand = $derived(brands[brandAt - 1]);
  const models = $derived(
    modelList.entries.filter(
      (m) =>
        shown(m) &&
        (!brand || m.brand_id === brand.id) &&
        matches(`${m.brand_name ?? ''} ${m.name}`),
    ),
  );
  const modelAt = $derived(Math.max(0, Math.min(modelCursor, models.length - 1)));
  const model = $derived(models[modelAt]);
  const current = $derived(side === 'left' ? brand : model);
  const list = $derived(side === 'left' ? brandList : modelList);

  const brandColumns: RefColumn[] = [
    {
      title: t('reflist.brand'),
      value: (e) => (e.is_active ? e.name : `${e.name} (${t('reflist.inactive')})`),
    },
  ];
  const modelColumns: RefColumn[] = [
    { title: t('reflist.brand'), value: (e) => e.brand_name ?? '' },
    { title: t('reflist.name'), value: (e) => e.name },
    {
      title: t('reflist.type'),
      value: (e) => (e.vehicle_type ? t(`reflist.type.${e.vehicle_type}`) : ''),
    },
    { title: t('reflist.shortCode'), value: (e) => e.short_code ?? '' },
    {
      title: t('reflist.status'),
      value: (e) => t(e.is_active ? 'reflist.active' : 'reflist.inactive'),
    },
  ];

  async function load(): Promise<void> {
    await Promise.all([brandList.load(), modelList.load()]);
  }

  onMount(() => {
    void load().then(() => brandTable?.focus());
  });

  function move(to: number): void {
    if (side === 'left') {
      brandCursor = Math.max(0, Math.min(brands.length, to));
      modelCursor = 0;
      void brandTable?.focus();
    } else {
      modelCursor = Math.max(0, Math.min(models.length - 1, to));
      void modelTable?.focus();
    }
  }

  function pane(next: 'left' | 'right'): void {
    side = next;
    void (next === 'left' ? brandTable : modelTable)?.focus();
  }

  /** One popup for both: a brand that is not in the list is added with its first model. */
  function add(): void {
    editing = { list: modelList, entry: null };
  }

  function edit(): void {
    if (current) editing = { list, entry: current };
  }

  $effect(() =>
    keys.mount(
      'screen',
      refKeys({
        move: (d) => move((side === 'left' ? brandAt : modelAt) + d),
        first: () => move(0),
        last: () => move(Number.MAX_SAFE_INTEGER),
        edit,
        add,
        refresh: () => void load(),
        toggle: () => void (current && list.toggle(current).then(load)),
        remove: () => void (current && list.remove(current).then(load)),
        merge: () => (merging = current ? { list, entry: current } : null),
        search: () => searchEl?.focus(),
        pane,
      }),
    ),
  );
</script>

<RefPage
  title={t(titleKey)}
  bind:query
  bind:showInactive
  bind:searchEl
  error={brandList.error || modelList.error}
  onadd={add}
  onrefresh={() => void load()}
>
  <div class="panes">
    <div class="pane brands">
      <RefTable
        bind:this={brandTable}
        label={t('reflist.brands')}
        rows={brands}
        columns={brandColumns}
        cursor={brandAt}
        active={side === 'left'}
        allRow={t('reflist.allBrands')}
        oncursor={(i) => {
          side = 'left';
          if (i !== brandCursor) modelCursor = 0;
          brandCursor = i;
        }}
        onopen={edit}
      />
    </div>
    <div class="pane">
      <RefTable
        bind:this={modelTable}
        label={t('reflist.models')}
        rows={models}
        columns={modelColumns}
        cursor={modelAt}
        active={side === 'right'}
        oncursor={(i) => {
          side = 'right';
          modelCursor = i;
        }}
        onopen={edit}
      />
    </div>
  </div>
</RefPage>

{#if editing}
  <RefEntryDialog
    kind={editing.list.kind}
    entry={editing.entry}
    brands={brandList.entries}
    brandId={brand?.id ?? null}
    onsaved={() => {
      editing = null;
      void load();
    }}
    onclose={() => {
      editing = null;
      void load();
    }}
  />
{/if}
{#if merging}
  <RefMergeDialog
    source={merging.entry}
    entries={merging.list.entries}
    onchoose={(target) => {
      const chosen = merging;
      merging = null;
      if (chosen) void chosen.list.merge(chosen.entry, target).then(load);
    }}
    onclose={() => (merging = null)}
  />
{/if}

<style>
  .panes {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--sp-3);
  }
  .pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .pane.brands {
    flex: 0 0 260px;
  }
</style>
