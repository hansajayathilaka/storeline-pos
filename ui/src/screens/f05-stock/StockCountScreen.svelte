<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Item, RefData, StockCountVariance } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import ItemSearchModal from '../f06-sales/ItemSearchModal.svelte';
  import { stockCountKeys } from './stockCount.keys';
  import { StockCountState } from './stockCount.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new StockCountState(
    untrack(() => tab.state),
    session.businessDate,
  );

  const canCount = $derived(session.can('stock.count'));
  const canPost = $derived(session.can('stock.adjust.approve'));
  const canSeeCost = $derived(session.can('items.view_cost'));

  let refdata = $state.raw<RefData | null>(null);
  let itemOpen = $state(false);
  let varianceOpen = $state(false);
  let variance = $state.raw<StockCountVariance | null>(null);
  let postOpen = $state(false);
  let approvalFor = $state<number | null>(null);
  let tokens = $state<Record<number, string>>({});
  let scanText = $state('');
  let openText = $state('');
  let message = $state('');

  const dirtyCount = $derived(vm.dirtyItemIds().length);

  onMount(() => {
    // The opening-stock menu entry starts in opening mode (a count already in progress keeps its mode).
    if (tab.screen === 'stock.opening' && vm.count === null) vm.setup.mode = 'OPENING';
    void api.refdata
      .list()
      .then((r) => (refdata = r))
      .catch(() => (refdata = null));
    queueMicrotask(() => document.getElementById('count-start')?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      stockCountKeys({
        addItem: () => {
          if (vm.isOpen && canCount) itemOpen = true;
        },
        save: () => void save(),
        refresh: () => void refresh(),
        variance: () => void openVariance(),
        cancel: () => void cancelCount(),
        post: () => void openPost(),
      }),
    ),
  );

  async function start(): Promise<void> {
    if (!canCount) {
      message = t('stockCount.noPermission');
      return;
    }
    if (await vm.start()) {
      tokens = {};
      toasts.show(t('stockCount.started'), 'success');
    }
  }

  async function open(): Promise<void> {
    const id = Number.parseInt(openText, 10);
    if (!Number.isInteger(id) || id <= 0) {
      message = t('stockCount.openIdRequired');
      return;
    }
    if (await vm.open(id)) openText = '';
  }

  async function refresh(): Promise<void> {
    if (!vm.count) return;
    await vm.open(vm.count.id);
  }

  /** Saves the changed lines; an opening recount stops at the approval the backend asks for. */
  async function save(): Promise<boolean> {
    if (!vm.count || !inputsReady()) return false;
    const outcome = await vm.save(tokens);
    if (outcome.ok) {
      if (dirtyCount === 0) toasts.show(t('stockCount.saved'), 'success');
      return true;
    }
    if ('approvalFor' in outcome) {
      if (outcome.approvalFor > 0) approvalFor = outcome.approvalFor;
      else message = t('stockCount.failed');
    }
    return false;
  }

  function onApproved(item: number, token: string): void {
    tokens = { ...tokens, [item]: token };
    approvalFor = null;
    void save();
  }

  async function scan(): Promise<void> {
    const code = scanText.trim();
    if (code === '' || !vm.count || !inputsReady()) return;
    // The re-read after a scan resets typed quantities, so the changed lines are saved first.
    if (vm.dirty && !(await save())) return;
    if (await vm.scan(code, undefined)) scanText = '';
  }

  async function openVariance(): Promise<void> {
    if (!vm.count || !inputsReady()) return;
    if (vm.dirty && !(await save())) return;
    if (await vm.loadVariance()) {
      variance = vm.variance;
      varianceOpen = true;
    }
  }

  async function openPost(): Promise<void> {
    if (!vm.count || !vm.isOpen) return;
    if (!canPost) {
      message = t('stockCount.postNeedsApprove');
      return;
    }
    if (!inputsReady()) return;
    if (vm.dirty && !(await save())) return;
    postOpen = true;
  }

  async function post(): Promise<void> {
    postOpen = false;
    if (await vm.post()) toasts.show(t('stockCount.posted'), 'success');
  }

  async function cancelCount(): Promise<void> {
    if (!vm.count || !vm.isOpen) return;
    const yes = await ui.confirm(t('stockCount.cancelTitle'), t('stockCount.cancelQuestion'));
    if (!yes) return;
    if (await vm.cancel()) toasts.show(t('stockCount.cancelled'), 'info');
  }

  function pickItem(item: Item): void {
    vm.pick(item);
  }

  function statusKey(s: string): string {
    return `stockCount.status.${s}`;
  }

  /** Picked items not yet counted: listed after the count's own lines. */
  const picked = $derived(vm.picked);
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('stockCount.title')}</h1>
      <p class="muted">{t('stockCount.subtitle')}</p>
    </div>
    {#if vm.count}
      <div class="meta">
        <span class="pill {vm.count.mode === 'OPENING' ? 'opening' : 'normal'}">
          {t(`stockCount.mode.${vm.count.mode}`)}
        </span>
        <span class="pill status">{t(statusKey(vm.count.status))}</span>
        <span class="mono muted">#{vm.count.id}</span>
        <span class="muted">{formatDate(vm.count.business_date)}</span>
      </div>
    {/if}
  </header>

  <ErrorPanel message={vm.error || message} />

  {#if !vm.count}
    <div class="setup">
      <fieldset class="modes" aria-label={t('stockCount.mode.label')}>
        <legend class="th">{t('stockCount.mode.label')}</legend>
        <label class="radio">
          <input type="radio" name="mode" value="NORMAL" bind:group={vm.setup.mode} />
          {t('stockCount.mode.NORMAL')}
        </label>
        <label class="radio">
          <input type="radio" name="mode" value="OPENING" bind:group={vm.setup.mode} />
          {t('stockCount.mode.OPENING')}
        </label>
      </fieldset>
      {#if vm.setup.mode === 'OPENING'}
        <p class="banner opening-banner" role="note">{t('stockCount.openingHint')}</p>
      {:else}
        <p class="muted">{t('stockCount.normalHint')}</p>
      {/if}

      <div class="grid">
        <label>
          <span class="th">{t('stockCount.businessDate')}</span>
          <input class="input" type="date" bind:value={vm.setup.businessDate} />
        </label>
        <label>
          <span class="th">{t('stockCount.category')}</span>
          <select
            class="input"
            bind:value={vm.setup.category}
            disabled={vm.setup.mode === 'OPENING'}
          >
            <option value="">{t('stockCount.allCategories')}</option>
            {#each refdata?.categories ?? [] as c (c.code)}
              <option value={c.name}>{c.name}</option>
            {/each}
          </select>
        </label>
        <label>
          <span class="th">{t('stockCount.make')}</span>
          <select class="input" bind:value={vm.setup.make} disabled={vm.setup.mode === 'OPENING'}>
            <option value="">{t('stockCount.allMakes')}</option>
            {#each refdata?.makes ?? [] as m (m.id)}<option value={m.name}>{m.name}</option>{/each}
          </select>
        </label>
        <label>
          <span class="th">{t('stockCount.binFrom')}</span>
          <input
            class="input"
            bind:value={vm.setup.binFrom}
            disabled={vm.setup.mode === 'OPENING'}
          />
        </label>
        <label>
          <span class="th">{t('stockCount.binTo')}</span>
          <input class="input" bind:value={vm.setup.binTo} disabled={vm.setup.mode === 'OPENING'} />
        </label>
        <label class="wide">
          <span class="th">{t('stockCount.note')}</span>
          <input class="input" bind:value={vm.setup.note} />
        </label>
      </div>
      <div class="actions">
        <button
          id="count-start"
          class="btn btn-primary"
          disabled={vm.busy}
          onclick={() => void start()}
        >
          {t('stockCount.start')}
        </button>
        <label class="open-by">
          <span class="th">{t('stockCount.openById')}</span>
          <span class="row">
            <input class="input mono" inputmode="numeric" bind:value={openText} />
            <button class="btn" disabled={vm.loading} onclick={() => void open()}>
              {t('common.open')}
            </button>
          </span>
        </label>
      </div>
    </div>
  {:else}
    {#if vm.count.mode === 'OPENING'}
      <p class="banner opening-banner" role="note">{t('stockCount.openingBanner')}</p>
    {/if}
    {#if vm.count.status === 'POSTED'}
      <p class="banner" role="status">
        {t('stockCount.postedBanner', { number: vm.count.number ?? '' })}
      </p>
    {/if}

    <div class="toolbar">
      <input
        class="input scan"
        placeholder={t('stockCount.scanPlaceholder')}
        aria-label={t('stockCount.scan')}
        bind:value={scanText}
        disabled={!vm.isOpen || vm.busy}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void scan();
          }
        }}
      />
      <button class="btn" disabled={!vm.isOpen || !canCount} onclick={() => (itemOpen = true)}>
        {t('stockCount.addItem')} <kbd>F3</kbd>
      </button>
      <button class="btn" disabled={!vm.isOpen || vm.busy} onclick={() => void save()}>
        {t('stockCount.saveCounts')} <kbd>F4</kbd>
        {#if dirtyCount > 0}<span class="dirty">{dirtyCount}</span>{/if}
      </button>
      <button class="btn" disabled={!vm.count || vm.busy} onclick={() => void openVariance()}>
        {t('stockCount.variance')} <kbd>F6</kbd>
      </button>
      <button class="btn" disabled={!vm.isOpen || vm.busy} onclick={() => void cancelCount()}>
        {t('stockCount.cancelCount')} <kbd>F7</kbd>
      </button>
      <button
        class="btn btn-primary"
        disabled={!vm.isOpen || vm.busy}
        onclick={() => void openPost()}
      >
        {t('stockCount.postCount')} <kbd>F8</kbd>
      </button>
      {#if !vm.isOpen}
        <button class="btn" onclick={() => vm.newCount()}>{t('stockCount.newCount')}</button>
      {/if}
    </div>

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('stockCount.code')}</th>
            <th>{t('stockCount.description')}</th>
            <th>{t('stockCount.bin')}</th>
            <th>{t('stockCount.unit')}</th>
            {#if vm.count.mode === 'NORMAL'}<th class="num">{t('stockCount.system')}</th>{/if}
            <th class="num">{t('stockCount.counted')}</th>
            {#if canSeeCost}<th class="num">{t('stockCount.unitCost')}</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each vm.count.lines as line (line.item_id)}
            <tr>
              <td class="mono">{line.code}</td>
              <td>
                {line.description}{#if line.approved}<span class="pill approved">
                    {t('stockCount.approvedBadge')}
                  </span>{/if}
              </td>
              <td class="mono">{line.bin}</td>
              <td>{line.unit}</td>
              {#if vm.count.mode === 'NORMAL'}<td class="num mono">
                  {formatQty(line.system_qty)}
                </td>{/if}
              <td class="num">
                {#if vm.isOpen}
                  <QtyInput
                    value={vm.typed[line.item_id] ?? 0}
                    label={t('stockCount.counted')}
                    testid={`count-qty-${line.item_id}`}
                    disabled={!canCount}
                    onchange={(v) => vm.setQty(line.item_id, v)}
                  />
                {:else}
                  <span class="mono">
                    {line.counted_qty === null ? '—' : formatQty(line.counted_qty)}
                  </span>
                {/if}
              </td>
              {#if canSeeCost}
                <td class="num">
                  {#if vm.isOpen}
                    <MoneyInput
                      value={vm.costs[line.item_id] ?? line.last_cost}
                      label={t('stockCount.unitCost')}
                      onchange={(c) => vm.setCost(line.item_id, c)}
                    />
                  {:else}
                    <span class="mono">
                      {line.unit_cost === null ? '—' : formatMoney(line.unit_cost)}
                    </span>
                  {/if}
                </td>
              {/if}
            </tr>
          {/each}
          {#each picked as p (p.id)}
            <tr class="picked">
              <td class="mono">{p.code}</td>
              <td>{p.description}<span class="pill">{t('stockCount.notYetCounted')}</span></td>
              <td class="mono">{p.bin}</td>
              <td>{p.unit}</td>
              {#if vm.count.mode === 'NORMAL'}<td class="num mono">—</td>{/if}
              <td class="num">
                <QtyInput
                  value={vm.typed[p.id] ?? 0}
                  label={t('stockCount.counted')}
                  onchange={(v) => vm.setQty(p.id, v)}
                />
              </td>
              {#if canSeeCost}<td></td>{/if}
            </tr>
          {:else}
            {#if vm.count.lines.length === 0}
              <tr>
                <td colspan="7" class="empty">{t('stockCount.noLines')}</td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </div>
    <p class="muted hint">
      <kbd>F3</kbd>
      {t('stockCount.hintAdd')} · <kbd>F4</kbd>
      {t('legend.saveCounts')} · <kbd>F6</kbd>
      {t('legend.variance')} · <kbd>F8</kbd>
      {t('legend.postCount')}
    </p>
  {/if}
</section>

{#if itemOpen}
  <ItemSearchModal onpick={(item) => pickItem(item)} onclose={() => (itemOpen = false)} />
{/if}

{#if varianceOpen && variance}
  <Modal
    label={t('stockCount.variance')}
    width={760}
    onbackdrop={() => (varianceOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (varianceOpen = false), legend: 'legend.close' }]}
  >
    <div class="dialog">
      <h2>{t('stockCount.varianceTitle')}</h2>
      <div class="tablewrap small">
        <table>
          <thead>
            <tr>
              <th>{t('stockCount.code')}</th>
              <th>{t('stockCount.description')}</th>
              <th class="num">{t('stockCount.system')}</th>
              <th class="num">{t('stockCount.counted')}</th>
              <th class="num">{t('stockCount.difference')}</th>
              <th class="num">{t('stockCount.value')}</th>
            </tr>
          </thead>
          <tbody>
            {#each variance.rows.filter((r) => r.difference !== null && r.difference !== 0) as r (r.item_id)}
              <tr>
                <td class="mono">{r.code}</td>
                <td>{r.description}</td>
                <td class="num mono">{formatQty(r.system_qty)}</td>
                <td class="num mono">{r.counted_qty === null ? '—' : formatQty(r.counted_qty)}</td>
                <td class="num mono">{r.difference === null ? '—' : formatQty(r.difference)}</td>
                <td class="num mono">{r.value === null ? '—' : formatMoney(r.value)}</td>
              </tr>
            {:else}
              <tr>
                <td colspan="6" class="empty">{t('stockCount.noVariance')}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="totals">
        {t('stockCount.uncountedItems')}: <strong>{variance.uncounted}</strong>
        · {t('stockCount.gainValue')}:
        <strong class="mono">
          {variance.gain_value === null ? '—' : formatMoney(variance.gain_value)}
        </strong>
        · {t('stockCount.lossValue')}:
        <strong class="mono">
          {variance.loss_value === null ? '—' : formatMoney(variance.loss_value)}
        </strong>
      </p>
      <div class="actions">
        <button class="btn" onclick={() => (varianceOpen = false)}>
          {t('legend.close')} <kbd>Esc</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if postOpen && vm.count}
  <Modal
    label={t('stockCount.postCount')}
    width={480}
    onbackdrop={() => (postOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (postOpen = false), legend: 'legend.cancel' }]}
  >
    <div class="dialog">
      <h2>{t('stockCount.postTitle')}</h2>
      <p class="muted">{t('stockCount.postHint')}</p>
      <fieldset class="modes" aria-label={t('stockCount.uncounted')}>
        <legend class="th">{t('stockCount.uncounted')}</legend>
        {#each ['KEEP', 'ZERO'] as const as mode (mode)}
          <label class="radio">
            <input type="radio" name="uncounted" value={mode} bind:group={vm.uncounted} />
            {t(`stockCount.uncountedMode.${mode}`)}
          </label>
        {/each}
      </fieldset>
      <div class="actions">
        <button class="btn" onclick={() => (postOpen = false)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" onclick={() => void post()}>
          {t('stockCount.postCount')} <kbd>Enter</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if approvalFor !== null}
  <ApprovalDialog
    action="stock.opening.approve"
    actionLabel={t('stockCount.approveRecount')}
    details={t('stockCount.approveRecountDetails')}
    entityType="item"
    entityId={approvalFor}
    onapproved={(token) => onApproved(approvalFor ?? 0, token)}
    onclose={() => (approvalFor = null)}
  />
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
    font-size: calc(22px * var(--fs-scale));
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .meta {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .setup {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    max-width: 820px;
  }
  .modes {
    display: flex;
    gap: var(--sp-4);
    border: 0;
    padding: 0;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-2) var(--sp-3);
  }
  .grid label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .grid .wide {
    grid-column: 1 / -1;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .open-by {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-left: auto;
  }
  .row {
    display: flex;
    gap: var(--sp-2);
  }
  .banner {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .opening-banner {
    background: var(--warning-bg);
    color: var(--warning);
    font-weight: 600;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    align-items: center;
  }
  .scan {
    flex: 1 1 220px;
  }
  .dirty {
    margin-left: 4px;
    padding: 0 6px;
    border-radius: 9px;
    background: var(--warning-bg);
    color: var(--warning);
    font-size: var(--fs-xs);
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .tablewrap.small {
    max-height: 320px;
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
  td.num,
  th.num {
    text-align: right;
    width: 130px;
  }
  tr.picked {
    background: var(--focus-fill);
  }
  .pill.opening {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .pill.approved {
    margin-left: var(--sp-2);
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
  .totals {
    margin: 0;
  }
</style>
