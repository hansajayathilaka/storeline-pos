<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { Customer } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import CustomerSearchModal from '../f06-sales/CustomerSearchModal.svelte';
  import WriteOffDialog from './WriteOffDialog.svelte';
  import { customerListKeys } from './customers.keys';
  import { CustomersState } from './customers.state.svelte';

  let { tab }: ScreenProps = $props();
  const list = new CustomersState(untrack(() => tab.state));
  let searchEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let createOpen = $state(false);
  const canCreate = $derived(session.can(['customers.create', 'customers.edit']));
  const canWriteOff = $derived(session.can('receivables.write_off'));
  let writeOffOpen = $state(false);

  onMount(() => {
    void list.run();
    void list.loadBalances();
    queueMicrotask(() => searchEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      customerListKeys({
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
        create: () => startCreate(),
        writeOff: () => startWriteOff(),
        refresh: () => refresh(),
        print: () => toasts.show(t('cust.printLater'), 'info'),
      }),
    ),
  );

  function refresh(): void {
    void list.run();
    void list.loadBalances();
  }

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function open(customer: Customer | undefined): Promise<void> {
    if (!customer) return;
    await openScreen('customers.card', { id: customer.id }, `${customer.code} · ${customer.name}`);
  }

  function startWriteOff(): void {
    if (!canWriteOff) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    writeOffOpen = true;
  }

  function writeOffPosted(count: number, total: number): void {
    writeOffOpen = false;
    toasts.show(t('writeOff.saved', { count, total: formatMoney(total) }), 'success');
    refresh();
  }

  function startCreate(): void {
    if (!canCreate) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    createOpen = true;
  }
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('cust.title')}</h1>
      <p class="muted">{t('cust.subtitle')}</p>
    </div>
    <div class="actions">
      {#if canCreate}
        <button class="btn" onclick={startCreate}>{t('cust.new')} <kbd>Ins</kbd></button>
      {/if}
      {#if canWriteOff}
        <button class="btn" onclick={startWriteOff}>{t('writeOff.open')} <kbd>Alt+W</kbd></button>
      {/if}
      <button class="btn" onclick={refresh}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
    </div>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('cust.search')}</span>
      <input
        bind:this={searchEl}
        class="input"
        placeholder={t('cust.searchPlaceholder')}
        bind:value={list.query}
        oninput={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('cust.group')}</span>
      <select
        class="input"
        aria-label={t('cust.group')}
        bind:value={list.group}
        onchange={() => void list.run()}
      >
        <option value="ALL">{t('cust.allGroups')}</option>
        <option value="RETAIL">{t('group.RETAIL')}</option>
        {#if moduleOn('mechanics') || list.group === 'MECHANIC'}<option value="MECHANIC">
            {t('group.MECHANIC')}
          </option>{/if}
        <option value="TRADE">{t('group.TRADE')}</option>
        <option value="OTHER">{t('group.OTHER')}</option>
      </select>
    </label>
  </div>

  <ErrorPanel message={list.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('cust.code')}</th>
          <th>{t('cust.name')}</th>
          <th>{t('cust.city')}</th>
          <th>{t('cust.group')}</th>
          <th class="num">{t('cust.balance')}</th>
          <th class="num">{t('cust.overdue')}</th>
          <th>{t('cust.hold')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as c, i (c.id)}
          <tr
            data-row={i}
            tabindex={i === list.cursor ? 0 : -1}
            class:cur={i === list.cursor}
            onfocus={() => (list.cursor = i)}
            onclick={() => void open(c)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void open(c);
              }
            }}
          >
            <td class="mono">{c.code}</td>
            <td>{c.name}</td>
            <td>{c.city}</td>
            <td>{t(`group.${c.group}`)}</td>
            <td class="num mono" class:neg={c.balance < 0}>{formatMoney(c.balance)}</td>
            <td class="num mono" class:neg={c.overdue > 0}>{formatMoney(c.overdue)}</td>
            <td>
              {#if c.on_hold}<span class="pill hold">{t('cust.hold')}</span>{/if}
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="7" class="empty">
              {list.loading ? t('common.loading') : t('cust.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> &nbsp;·&nbsp; <kbd>Enter</kbd>
    {t('cust.open')} &nbsp;·&nbsp; <kbd>Ins</kbd>
    {t('cust.new')} &nbsp;·&nbsp; <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

{#if writeOffOpen}
  <WriteOffDialog
    onclose={() => (writeOffOpen = false)}
    onposted={(res) => writeOffPosted(res.rows.length, res.total)}
  />
{/if}

{#if createOpen}
  <CustomerSearchModal
    startCreating
    onclose={() => (createOpen = false)}
    onpick={(c) => {
      createOpen = false;
      if (c) void open(c);
      else void list.run();
    }}
  />
{/if}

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
  .actions {
    display: flex;
    gap: var(--sp-2);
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
    min-width: 220px;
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
  .neg {
    color: var(--danger);
  }
  .pill.hold {
    padding: 0 6px;
    border-radius: 3px;
    background: var(--warning-bg);
    color: var(--warning);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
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
