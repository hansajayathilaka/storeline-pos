<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { Supplier } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { supplierListKeys } from './suppliers.keys';
  import { SuppliersState } from './suppliers.state.svelte';

  let { tab }: ScreenProps = $props();
  const list = new SuppliersState(untrack(() => tab.state));
  let searchEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();

  onMount(() => {
    void list.run();
    queueMicrotask(() => searchEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      supplierListKeys({
        move: (d) => {
          list.setCursor(list.cursor + d);
          void focusRow();
        },
        first: () => {
          list.setCursor(0);
          void focusRow();
        },
        last: () => {
          list.setCursor(list.rows.length - 1);
          void focusRow();
        },
        open: () => void open(list.rows[list.cursor]),
        refresh: () => void list.run(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function open(supplier: Supplier | undefined): Promise<void> {
    if (!supplier) return;
    await openScreen('suppliers.card', { id: supplier.id }, `${supplier.code} · ${supplier.name}`);
  }
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('sup.title')}</h1>
      <p class="muted">{t('sup.subtitle')}</p>
    </div>
    <button class="btn" onclick={() => void list.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('sup.search')}</span>
      <input
        bind:this={searchEl}
        class="input"
        placeholder={t('sup.searchPlaceholder')}
        bind:value={list.query}
        oninput={() => void list.run()}
      />
    </label>
  </div>

  <ErrorPanel message={list.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('sup.code')}</th>
          <th>{t('sup.name')}</th>
          <th>{t('sup.city')}</th>
          <th class="num">{t('sup.terms')}</th>
          <th class="num">{t('sup.balance')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as s, i (s.id)}
          <tr
            data-row={i}
            tabindex={i === list.cursor ? 0 : -1}
            class:cur={i === list.cursor}
            onfocus={() => (list.cursor = i)}
            onclick={() => void open(s)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void open(s);
              }
            }}
          >
            <td class="mono">{s.code}</td>
            <td>{s.name}</td>
            <td>{s.city}</td>
            <td class="num">{s.terms_days}</td>
            <td class="num mono" class:owed={s.balance > 0}>{formatMoney(s.balance)}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="5" class="empty">
              {list.loading ? t('common.loading') : t('sup.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('sup.open')} · <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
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
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 1;
    min-width: 240px;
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
  .owed {
    font-weight: 600;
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
