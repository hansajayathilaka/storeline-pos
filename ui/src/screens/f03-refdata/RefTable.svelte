<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { RefListEntry } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import { rowKey } from './refdata.state.svelte';

  export interface RefColumn {
    title: string;
    value: (entry: RefListEntry) => string;
  }

  interface Props {
    label: string;
    rows: RefListEntry[];
    columns: RefColumn[];
    cursor: number;
    /** The pane the keys act on; its cursor row takes focus. */
    active?: boolean;
    /** Text of a first row that stands for "no entry chosen" (the brand pane). */
    allRow?: string;
    oncursor: (index: number) => void;
    onopen: () => void;
  }
  let { label, rows, columns, cursor, active = true, allRow, oncursor, onopen }: Props = $props();

  let body: HTMLElement | undefined = $state();
  const offset = $derived(allRow === undefined ? 0 : 1);
  const count = $derived(rows.length + offset);

  /** Focus the cursor row, unless the user is typing in the search box. */
  export async function focus(): Promise<void> {
    await tick();
    body?.querySelector<HTMLElement>(`[data-row="${cursor}"]`)?.focus();
  }

  $effect(() => {
    void cursor;
    void count;
    if (!active) return;
    untrack(() => {
      const el = document.activeElement;
      const typing = el instanceof HTMLInputElement || el instanceof HTMLSelectElement;
      if (!typing && !el?.closest('[role="dialog"]')) void focus();
    });
  });
</script>

<div class="tablewrap" class:active>
  <table aria-label={label}>
    <thead>
      <tr>
        {#each columns as c (c.title)}<th>{c.title}</th>{/each}
      </tr>
    </thead>
    <tbody bind:this={body}>
      {#if allRow !== undefined}
        <tr
          data-row="0"
          tabindex={cursor === 0 ? 0 : -1}
          class:cur={cursor === 0}
          onfocus={() => oncursor(0)}
        >
          <td colspan={columns.length}>{allRow}</td>
        </tr>
      {/if}
      {#each rows as entry, i (rowKey(entry))}
        <tr
          data-row={i + offset}
          tabindex={i + offset === cursor ? 0 : -1}
          class:cur={i + offset === cursor}
          class:off={!entry.is_active}
          onfocus={() => oncursor(i + offset)}
          ondblclick={onopen}
        >
          {#each columns as c (c.title)}<td>{c.value(entry)}</td>{/each}
        </tr>
      {/each}
      {#if count === 0}
        <!-- Focusable, so an empty pane can hold the focus and stay the active one. -->
        <tr data-row="0" tabindex="0" onfocus={() => oncursor(0)}>
          <td colspan={columns.length} class="empty">{t('reflist.empty')}</td>
        </tr>
      {/if}
    </tbody>
  </table>
</div>

<style>
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .tablewrap.active {
    border-color: var(--border-strong);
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
  tbody tr {
    cursor: pointer;
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tr.off {
    color: var(--text-muted);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
</style>
