<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { AdjustmentReason, Item, RefData } from '../../lib/api/types';
  import { formatDate } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';
  import WarningBanner from '../../lib/components/WarningBanner.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import ItemSearchModal from '../f06-sales/ItemSearchModal.svelte';
  import { adjustmentKeys } from './adjustment.keys';
  import { AdjustmentState } from './adjustment.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new AdjustmentState(
    untrack(() => tab.state),
    session.businessDate,
  );

  const REASONS: AdjustmentReason[] = [
    'DAMAGED',
    'LOST',
    'FOUND',
    'WARRANTY_REPLACEMENT',
    'OWN_USE',
    'OTHER',
  ];
  const canEdit = $derived(session.can('stock.adjust'));
  const canPost = $derived(session.can('stock.adjust.approve'));
  const canSeeCost = $derived(session.can('items.view_cost'));
  const readOnly = $derived(!vm.isDraft || !canEdit);

  let openText = $state('');
  let refdata = $state.raw<RefData | null>(null);
  let itemOpen = $state(false);
  let approvalOpen = $state(false);
  let message = $state('');

  onMount(() => {
    void api.refdata
      .list()
      .then((r) => (refdata = r))
      .catch(() => (refdata = null));
  });

  $effect(() =>
    keys.mount(
      'screen',
      adjustmentKeys({
        addItem: () => {
          if (!readOnly) itemOpen = true;
        },
        save: () => void save(),
        post: () => void post(),
      }),
    ),
  );

  /** Allows a fraction only for units that take one (the unit list decides). */
  function allowsDecimals(unit: string): boolean {
    return refdata?.units.find((u) => u.code === unit)?.allows_decimals ?? true;
  }

  async function save(): Promise<void> {
    if (!canEdit) {
      message = t('adjustment.noPermission');
      return;
    }
    if (!inputsReady()) return;
    if (await vm.save()) toasts.show(t('adjustment.saved'), 'success');
  }

  async function open(): Promise<void> {
    const id = Number.parseInt(openText, 10);
    if (!Number.isInteger(id) || id <= 0) {
      message = t('adjustment.openIdRequired');
      return;
    }
    if (await vm.open(id)) openText = '';
  }

  async function post(): Promise<void> {
    if (!canPost) {
      message = t('adjustment.postNeedsApprove');
      return;
    }
    if (!vm.isDraft || !inputsReady()) return;
    const yes = await ui.confirm(t('adjustment.postTitle'), t('adjustment.postQuestion'));
    if (!yes) return;
    await attemptPost();
  }

  /** One post attempt: the outcome decides whether to ask for an acknowledgement or an approval. */
  async function attemptPost(): Promise<void> {
    const outcome = await vm.post();
    if (outcome.status === 'posted') {
      toasts.show(t('adjustment.posted'), 'success');
    } else if (outcome.status === 'approval') {
      approvalOpen = true;
    }
    // 'warnings' shows the banner; 'failed' shows the error panel.
  }

  function acknowledge(): void {
    vm.acknowledgeWarnings();
    void attemptPost();
  }

  function onApproved(token: string): void {
    approvalOpen = false;
    vm.setApproval(token);
    void attemptPost();
  }

  function pickItem(item: Item): void {
    vm.pick(item);
  }

  function reasonKey(r: AdjustmentReason): string {
    return `adjustment.reason.${r}`;
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('adjustment.title')}</h1>
      <p class="muted">{t('adjustment.subtitle')}</p>
    </div>
    {#if vm.adjustment}
      <div class="meta">
        <span class="pill status">{t(`adjustment.status.${vm.adjustment.status}`)}</span>
        <span class="mono">{vm.adjustment.number ?? `#${vm.adjustment.id}`}</span>
        <span class="muted">{formatDate(vm.adjustment.business_date)}</span>
      </div>
    {/if}
  </header>

  <ErrorPanel message={vm.error || message} />
  {#if vm.warnings.length > 0 && vm.isDraft}
    <WarningBanner warnings={vm.warnings} onacknowledge={() => acknowledge()} />
  {/if}

  <div class="fields">
    <label>
      <span class="th">{t('adjustment.reasonLabel')}</span>
      <select
        class="input"
        bind:value={vm.setup.reason}
        disabled={readOnly}
        onchange={() => vm.touch()}
      >
        {#each REASONS as r (r)}
          <option value={r}>{t(reasonKey(r))}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="th">{t('adjustment.businessDate')}</span>
      <input
        class="input"
        type="date"
        bind:value={vm.setup.businessDate}
        disabled={!!vm.adjustment}
      />
    </label>
    <label class="grow">
      <span class="th">{t('adjustment.note')}</span>
      <input
        class="input"
        value={vm.setup.note}
        disabled={readOnly}
        oninput={(e) => {
          vm.setup.note = (e.currentTarget as HTMLInputElement).value;
          vm.touch();
        }}
      />
    </label>
    <div class="open-by">
      <span class="th">{t('adjustment.openById')}</span>
      <span class="row">
        <input class="input mono" inputmode="numeric" bind:value={openText} />
        <button class="btn" disabled={vm.busy} onclick={() => void open()}>
          {t('common.open')}
        </button>
      </span>
    </div>
  </div>

  <div class="toolbar">
    <button class="btn" disabled={readOnly || vm.busy} onclick={() => (itemOpen = true)}>
      {t('adjustment.addItem')} <kbd>F3</kbd>
    </button>
    <button class="btn" disabled={readOnly || vm.busy} onclick={() => void save()}>
      {t('adjustment.saveDraft')} <kbd>F4</kbd>
    </button>
    <button
      class="btn btn-primary"
      disabled={!vm.canPostNow || !canPost}
      onclick={() => void post()}
    >
      {t('adjustment.post')} <kbd>F8</kbd>
    </button>
    {#if vm.adjustment}
      <button class="btn" onclick={() => vm.newAdjustment()}>
        {t('adjustment.newAdjustment')}
      </button>
    {:else}
      <span class="muted">{t('adjustment.newHint')}</span>
    {/if}
  </div>

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('adjustment.code')}</th>
          <th>{t('adjustment.description')}</th>
          <th>{t('adjustment.unit')}</th>
          <th class="num">{t('adjustment.qty')}</th>
          {#if canSeeCost}<th class="num">{t('adjustment.unitCost')}</th>{/if}
          <th>{t('adjustment.lineNote')}</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each vm.lines as line (line.key)}
          <tr>
            <td class="mono">{line.code}</td>
            <td>{line.description}</td>
            <td>{line.unit}</td>
            <td class="num">
              <QtyInput
                value={line.qty}
                label={t('adjustment.qty')}
                allowNegative
                allowDecimals={allowsDecimals(line.unit)}
                disabled={readOnly}
                onchange={(q) => vm.setQty(line.key, q)}
              />
            </td>
            {#if canSeeCost}
              <td class="num">
                <MoneyInput
                  value={line.unit_cost}
                  label={t('adjustment.unitCost')}
                  disabled={readOnly || line.qty < 0}
                  onchange={(c) => vm.setCost(line.key, c)}
                />
              </td>
            {/if}
            <td>
              <input
                class="input"
                aria-label={t('adjustment.lineNote')}
                value={line.note}
                disabled={readOnly}
                onchange={(e) => vm.setNote(line.key, (e.currentTarget as HTMLInputElement).value)}
              />
            </td>
            <td>
              {#if !readOnly}
                <button
                  class="btn ghost"
                  aria-label={t('adjustment.removeLine')}
                  onclick={() => vm.remove(line.key)}
                >
                  ✕
                </button>
              {/if}
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="7" class="empty">{t('adjustment.noLines')}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="muted hint">{t('adjustment.signHint')}</p>
</section>

{#if itemOpen}
  <ItemSearchModal onpick={(item) => pickItem(item)} onclose={() => (itemOpen = false)} />
{/if}

{#if approvalOpen && vm.adjustment}
  <ApprovalDialog
    action="stock.adjust.approve"
    actionLabel={t('adjustment.approveTitle')}
    details={t('adjustment.approveDetails')}
    entityType="stock_adjustment"
    entityId={vm.adjustment.id}
    onapproved={(token) => onApproved(token)}
    onclose={() => (approvalOpen = false)}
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
  .meta {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
  }
  .fields label,
  .open-by {
    display: flex;
    flex: 1 1 150px;
    flex-direction: column;
    gap: 2px;
  }
  .fields label.grow {
    flex: 2 1 240px;
  }
  .open-by .row {
    display: flex;
    gap: var(--sp-2);
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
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
  td.num,
  th.num {
    text-align: right;
    width: 130px;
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
