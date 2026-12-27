<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { RefListEntry } from '../../lib/api/types';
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
  const kind = untrack(() => (tab.screen === 'refdata.categories' ? 'CATEGORY' : 'MAKE'));
  const list = new RefList(kind);

  let query = $state('');
  let showInactive = $state(false);
  let cursor = $state(0);
  let searchEl: HTMLInputElement | undefined = $state();
  let table: { focus: () => Promise<void> } | undefined = $state();
  let editing = $state.raw<{ entry: RefListEntry | null } | null>(null);
  let merging = $state.raw<RefListEntry | null>(null);

  const rows = $derived(
    list.entries.filter(
      (e) =>
        (showInactive || e.is_active) && e.name.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );
  // A filter can leave the cursor past the end.
  const at = $derived(Math.max(0, Math.min(cursor, rows.length - 1)));
  const current = $derived(rows[at]);

  const status: RefColumn = {
    title: t('refdata.status'),
    value: (e) => t(e.is_active ? 'refdata.active' : 'refdata.inactive'),
  };
  const columns: RefColumn[] =
    kind === 'MAKE'
      ? [{ title: t('refdata.name'), value: (e) => e.name }, status]
      : [
          { title: t('refdata.name'), value: (e) => e.name },
          { title: t('refdata.shortCode'), value: (e) => e.short_code ?? '' },
          {
            title: t('refdata.parent'),
            value: (e) => list.entries.find((p) => p.id === e.parent_id)?.name ?? '',
          },
          {
            title: t('refdata.margin'),
            value: (e) => (e.default_margin_bp === null ? '' : formatPct(e.default_margin_bp)),
          },
          status,
        ];

  onMount(() => {
    void list.load().then(() => table?.focus());
  });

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

<RefPage
  title={t(kind === 'MAKE' ? 'screen.makes' : 'screen.categories')}
  bind:query
  bind:showInactive
  bind:searchEl
  error={list.error}
  onadd={() => (editing = { entry: null })}
  onrefresh={() => void list.load()}
>
  <RefTable
    bind:this={table}
    label={t(kind === 'MAKE' ? 'screen.makes' : 'screen.categories')}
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
