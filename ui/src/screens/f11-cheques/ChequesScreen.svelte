<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { Cheque, ChequeDueFilter, ChequeStatus } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { chequeKeys } from './cheques.keys';
  import { ChequesState } from './cheques.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new ChequesState(untrack(() => tab.state));

  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();

  let returnOpen = $state(false);
  let returnReason = $state('');
  let reasonEl: HTMLInputElement | undefined = $state();

  const STATUSES: ChequeStatus[] = [
    'RECEIVED',
    'PDC',
    'DEPOSITED',
    'CLEARED',
    'RETURNED',
    'ISSUED',
    'CANCELLED',
    'CLOSED',
  ];
  const DUES: ChequeDueFilter[] = ['ALL', 'TODAY', 'OVERDUE', 'NEXT7'];

  onMount(() => {
    void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      chequeKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(vm.rows.length - 1);
          void focusRow();
        },
        run: () => void vm.run(),
        deposit: () => void deposit(),
        clear: () => void clear(),
        returnCheque: () => void openReturn(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  async function deposit(): Promise<void> {
    if (await vm.deposit()) toasts.show(t('cheques.deposited'), 'success');
  }

  async function clear(): Promise<void> {
    if (await vm.clear()) toasts.show(t('cheques.cleared'), 'success');
  }

  function openReturn(): void {
    const cheque = vm.current();
    if (!cheque || cheque.status !== 'DEPOSITED') {
      toasts.show(t('cheques.returnOnlyDeposited'), 'warning');
      return;
    }
    returnReason = '';
    returnOpen = true;
    queueMicrotask(() => reasonEl?.focus());
  }

  async function submitReturn(): Promise<void> {
    if (returnReason.trim() === '') {
      toasts.show(t('cheques.reasonRequired'), 'warning');
      return;
    }
    if (await vm.returnCheque(returnReason)) {
      returnOpen = false;
      toasts.show(t('cheques.returned'), 'success');
    }
  }

  function canDeposit(c: Cheque): boolean {
    return c.status === 'RECEIVED' || c.status === 'PDC';
  }
  function canClear(c: Cheque): boolean {
    return c.status === 'DEPOSITED' || c.status === 'ISSUED';
  }
  function canReturn(c: Cheque): boolean {
    return c.status === 'DEPOSITED';
  }
  function statusClass(c: Cheque): string {
    return c.status.toLowerCase();
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('cheques.title')}</h1>
      <p class="muted">{t('cheques.subtitle')}</p>
    </div>
    <div class="tools">
      <button
        class="btn"
        disabled={!vm.current() || !canDeposit(vm.current()!) || vm.busy}
        onclick={() => void deposit()}
      >
        {t('cheques.deposit')} <kbd>F6</kbd>
      </button>
      <button
        class="btn"
        disabled={!vm.current() || !canClear(vm.current()!) || vm.busy}
        onclick={() => void clear()}
      >
        {t('cheques.clear')} <kbd>F7</kbd>
      </button>
      <button
        class="btn"
        disabled={!vm.current() || !canReturn(vm.current()!) || vm.busy}
        onclick={openReturn}
      >
        {t('cheques.return')} <kbd>F8</kbd>
      </button>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('cheques.query')}</span>
      <input
        bind:this={queryEl}
        class="input"
        placeholder={t('cheques.queryPlaceholder')}
        bind:value={vm.filters.query}
        oninput={() => void vm.run()}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void vm.run();
          }
        }}
      />
    </label>
    <label>
      <span class="th">{t('cheques.status')}</span>
      <select
        class="input"
        aria-label={t('cheques.status')}
        bind:value={vm.filters.status}
        onchange={() => void vm.run()}
      >
        <option value="ALL">{t('cheques.statusAll')}</option>
        {#each STATUSES as status (status)}
          <option value={status}>{t(`cheques.status.${status}`)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="th">{t('cheques.direction')}</span>
      <select
        class="input"
        aria-label={t('cheques.direction')}
        bind:value={vm.filters.direction}
        onchange={() => void vm.run()}
      >
        <option value="ALL">{t('cheques.directionAll')}</option>
        <option value="IN">{t('cheques.direction.IN')}</option>
        <option value="OUT">{t('cheques.direction.OUT')}</option>
      </select>
    </label>
    <label>
      <span class="th">{t('cheques.due')}</span>
      <select
        class="input"
        aria-label={t('cheques.due')}
        bind:value={vm.filters.due}
        onchange={() => void vm.run()}
      >
        {#each DUES as due (due)}
          <option value={due}>{t(`cheques.due.${due}`)}</option>
        {/each}
      </select>
    </label>
  </div>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('cheques.dueDate')}</th>
          <th>{t('cheques.chequeNo')}</th>
          <th>{t('cheques.bank')}</th>
          <th>{t('cheques.party')}</th>
          <th>{t('cheques.direction')}</th>
          <th class="num">{t('cheques.amount')}</th>
          <th>{t('cheques.status')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each vm.rows as cheque, i (cheque.id)}
          <tr
            data-row={i}
            tabindex={i === vm.cursor ? 0 : -1}
            class:cur={i === vm.cursor}
            onfocus={() => (vm.cursor = i)}
            onclick={() => (vm.cursor = i)}
          >
            <td class="mono">{formatDate(cheque.cheque_date)}</td>
            <td class="mono">{cheque.cheque_no}</td>
            <td>{cheque.bank}<span class="muted"> · {cheque.branch}</span></td>
            <td>{cheque.customer_name ?? cheque.supplier_name ?? cheque.payee}</td>
            <td>{t(`cheques.direction.${cheque.direction}`)}</td>
            <td class="num mono">{formatMoney(cheque.amount)}</td>
            <td>
              <span class="pill {statusClass(cheque)}">{t(`cheques.status.${cheque.status}`)}</span>
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="7" class="empty">
              {vm.loading ? t('common.loading') : t('cheques.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>F6</kbd>
    {t('legend.deposit')} · <kbd>F7</kbd>
    {t('legend.clearCheque')} · <kbd>F8</kbd>
    {t('legend.returnCheque')}
  </p>
</section>

{#if returnOpen}
  <Modal
    label={t('cheques.return')}
    width={460}
    onbackdrop={() => (returnOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (returnOpen = false), legend: 'legend.close' }]}
  >
    <div class="dialog">
      <h2>{t('cheques.returnTitle')}</h2>
      <p class="muted">{t('cheques.returnHint')}</p>
      <input
        bind:this={reasonEl}
        class="input"
        data-autofocus
        aria-label={t('cheques.reason')}
        placeholder={t('cheques.reasonPlaceholder')}
        bind:value={returnReason}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void submitReturn();
          }
        }}
      />
      <div class="actions">
        <button class="btn" onclick={() => (returnOpen = false)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" onclick={() => void submitReturn()}>
          {t('cheques.return')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-height: 0;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: 22px;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex: 1 1 150px;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 2 1 240px;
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
  .pill.received,
  .pill.pdc {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.deposited {
    background: var(--surface-2);
    color: var(--text);
  }
  .pill.cleared {
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
  }
  .pill.returned,
  .pill.cancelled {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .pill.issued {
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
  }
  .dialog h2 {
    font-size: 17px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
</style>
