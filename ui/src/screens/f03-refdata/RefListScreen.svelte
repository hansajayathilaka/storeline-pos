<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { RefListEntry, RefListKind } from '../../lib/api/types';
  import { formatPct } from '../../lib/format';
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
  /** Countries, units and banks share this screen, with a list selector (F03 §6). */
  const SHARED = ['COUNTRY', 'UNIT', 'BANK'] as const;
  const shared = untrack(() => tab.screen === 'refdata.lists');
  let kind = $state<RefListKind>(
    untrack(() => {
      if (shared) return (tab.state.kind as RefListKind | undefined) ?? 'COUNTRY';
      return tab.screen === 'refdata.categories' ? 'CATEGORY' : 'MAKE';
    }),
  );
  const list = $derived(new RefList(kind));

  let query = $state('');
  let showInactive = $state(false);
  let cursor = $state(0);
  let searchEl: HTMLInputElement | undefined = $state();
  let table: { focus: () => Promise<void> } | undefined = $state();
  let editing = $state.raw<{ entry: RefListEntry | null } | null>(null);
  let merging = $state.raw<RefListEntry | null>(null);

  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return list.entries.filter(
      (e) =>
        (showInactive || e.is_active) && `${e.name} ${e.code ?? ''}`.toLowerCase().includes(q),
    );
  });
  // A filter can leave the cursor past the end.
  const at = $derived(Math.max(0, Math.min(cursor, rows.length - 1)));
  const current = $derived(rows[at]);

  const status: RefColumn = {
    title: t('reflist.status'),
    value: (e) => t(e.is_active ? 'reflist.active' : 'reflist.inactive'),
  };
  const nameColumn: RefColumn = { title: t('reflist.name'), value: (e) => e.name };
  const codeColumn: RefColumn = { title: t('reflist.code'), value: (e) => e.code ?? '' };
  const columns: RefColumn[] = $derived.by(() => {
    if (kind === 'UNIT') {
      const decimals: RefColumn = {
        title: t('reflist.allowsDecimal'),
        value: (e) => t(e.allows_decimal ? 'common.yes' : 'common.no'),
      };
      return [codeColumn, nameColumn, decimals, status];
    }
    if (kind === 'BANK') return [codeColumn, nameColumn, status];
    if (kind !== 'CATEGORY') return [nameColumn, status];
    return [
      nameColumn,
      { title: t('reflist.shortCode'), value: (e) => e.short_code ?? '' },
      {
        title: t('reflist.parent'),
        value: (e) => list.entries.find((p) => p.id === e.parent_id)?.name ?? '',
      },
      {
        title: t('reflist.margin'),
        value: (e) => (e.default_margin_bp === null ? '' : formatPct(e.default_margin_bp)),
      },
      status,
    ];
  });
  const title = $derived(
    t(shared ? 'screen.lists' : kind === 'MAKE' ? 'screen.makes' : 'screen.categories'),
  );
  const tableLabel = $derived(shared ? t(`reflist.kind.${kind}`) : title);

  onMount(() => {
    void list.load().then(() => table?.focus());
  });

  function choose(next: RefListKind): void {
    kind = next;
    tab.state.kind = next;
    cursor = 0;
    query = '';
    void list.load();
  }

  function move(to: number): void {
    cursor = Math.max(0, Math.min(rows.length - 1, to));
    void table?.focus();
  }

  $effect(() =>
    keys.mount(
      'screen',
      refKeys({
        move: (d) => move(at + d),
        first: () => move(0),
        last: () => move(rows.length - 1),
        edit: () => {
          if (current) editing = { entry: current };
        },
        add: () => (editing = { entry: null }),
        refresh: () => void list.load(),
        toggle: () => void (current && list.toggle(current)),
        remove: () => void (current && list.remove(current)),
        merge: () => (merging = current ?? null),
        search: () => searchEl?.focus(),
      }),
    ),
  );
</script>

{#snippet selector()}
  <label class="selector">
    <span class="th">{t('reflist.list')}</span>
    <select
      class="input"
      value={kind}
      onchange={(e) => choose(e.currentTarget.value as RefListKind)}
    >
      {#each SHARED as k (k)}<option value={k}>{t(`reflist.kind.${k}`)}</option>{/each}
    </select>
  </label>
{/snippet}

<RefPage
  {title}
  selector={shared ? selector : undefined}
  bind:query
  bind:showInactive
  bind:searchEl
  error={list.error}
  onadd={() => (editing = { entry: null })}
  onrefresh={() => void list.load()}
>
  <RefTable
    bind:this={table}
    label={tableLabel}
    {rows}
    {columns}
    cursor={at}
    oncursor={(i) => (cursor = i)}
    onopen={() => current && (editing = { entry: current })}
  />
</RefPage>

{#if editing}
  <RefEntryDialog
    {kind}
    entry={editing.entry}
    parents={list.entries}
    onsaved={() => {
      editing = null;
      void list.load();
    }}
    onclose={() => (editing = null)}
  />
{/if}
{#if merging}
  <RefMergeDialog
    source={merging}
    entries={list.entries}
    onchoose={(target) => {
      const source = merging;
      merging = null;
      if (source) void list.merge(source, target);
    }}
    onclose={() => (merging = null)}
  />
{/if}

<style>
  .selector {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
