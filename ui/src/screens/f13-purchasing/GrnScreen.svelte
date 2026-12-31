<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    GrnExtraCost,
    Item,
    PrintKind,
    PrintPreviewResult,
    Supplier,
  } from '../../lib/api/types';
  import { formatMoney, formatQty } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { documentText } from '../../lib/print/documentText';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LookupField, { type LookupOption } from '../../lib/components/LookupField.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import WarningBanner from '../../lib/components/WarningBanner.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { tabs } from '../../lib/shell/tabs.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import ItemSearchModal from '../f06-sales/ItemSearchModal.svelte';
  import SupplierSearchModal from '../f12-suppliers/SupplierSearchModal.svelte';
  import ReasonDialog from '../../lib/components/ReasonDialog.svelte';
  import TextPrintDialog from '../../lib/components/TextPrintDialog.svelte';
  import type { PurchaseReturnDetail } from '../../lib/api/generated/PurchaseReturnDetail';
  import PurchaseReturnDialog from './PurchaseReturnDialog.svelte';
  import GrnLineGrid from './GrnLineGrid.svelte';
  import { grnKeys } from './grn.keys';
  import { GrnState } from './grn.state.svelte';

  let { tab }: ScreenProps = $props();
  const tabId = untrack(() => tab.id);
  const businessDate = session.businessDate;

  const vm = new GrnState(
    untrack(() => tab.state),
    untrack(() => tab.params),
    () => {
      tabs.setDirty(tabId, vm.isDirty);
      tabs.persist();
    },
  );

  let itemOpen = $state(false);
  let supplierOpen = $state(false);
  let extraOpen = $state(false);
  let preview = $state.raw<PrintPreviewResult | null>(null);
  let extras = $state<GrnExtraCost[]>([]);
  let supplierBtn: HTMLButtonElement | undefined = $state();
  interface Focusable {
    focus: () => void;
  }
  interface GridHandle {
    focusCell: (index: number, col?: 'qty' | 'price' | 'disc' | 'margin') => void;
  }
  let lookup = $state<Focusable>();
  let grid = $state<GridHandle>();

  const draft = $derived(vm.draft);
  // Costs are absent without items.view_cost (SEC-009): show a dash, not zero.
  const moneyOrDash = (value: number | null | undefined, sign = '') =>
    value == null ? '—' : `${sign}${formatMoney(value)}`;
  // Costs are absent without items.view_cost (SEC-009): so is the difference.
  const difference = $derived(
    draft && draft.supplier_invoice_total !== null && vm.totals?.grand_total != null
      ? vm.totals.grand_total - draft.supplier_invoice_total
      : null,
  );

  const canReturn = $derived(vm.posted?.status === 'POSTED' && session.can('stock.receive.post'));
  const canReverse = $derived(
    vm.posted?.status === 'POSTED' && session.can('stock.receive.reverse'),
  );
  let dialog = $state<'return' | 'reverse' | null>(null);

  function openDialog(which: 'return' | 'reverse', allowed: boolean): void {
    if (!allowed) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    dialog = which;
  }
  let printed = $state.raw<{ id: number; number: string; content: string } | null>(null);

  /** F13-FR-020: the return is posted; show its document. */
  async function returned(posted: PurchaseReturnDetail): Promise<void> {
    dialog = null;
    const number = posted.number ?? '';
    toasts.show(t('grnDoc.return.posted', { number }), 'success');
    try {
      const content = await documentText('PURCHASE_RETURN', posted.id);
      printed = { id: posted.id, number, content };
    } catch {
      // The return is posted; it can be printed again later.
    }
  }

  async function reverse(reason: string, requestId: string): Promise<void> {
    const grn = vm.posted;
    if (!grn) return;
    await api.direct('grn_reverse', { client_request_id: requestId, grn_id: grn.id, reason });
    dialog = null;
    toasts.show(t('grnDoc.reversed', { number: grn.number }), 'success');
    await vm.loadPosted(grn.id);
  }

  onMount(() => {
    const initial = untrack(() => tab.params);
    void vm.init().then(() => {
      if (vm.posted) tabs.setTitle(tabId, vm.posted.number);
      else if (initial.draft) tabs.setTitle(tabId, `${t('screen.grn')} · ${t('grnDoc.draftTag')}`);
      else tabs.setTitle(tabId, `${t('screen.grn')} · NEW`);
      if (!vm.readOnly) void tick().then(() => supplierBtn?.focus());
    });
  });

  $effect(() =>
    keys.mount(
      'screen',
      grnKeys({
        item: () => void openItem(),
        supplier: () => openSupplier(),
        extraCosts: () => openExtras(),
        post: () => void post(),
        park: () => void park(),
        print: () => void printFlow(),
        acknowledge: () => void acknowledgeAndPost(),
        returnGoods: () => openDialog('return', canReturn),
        reverse: () => openDialog('reverse', canReverse),
        posted: () => vm.posted?.status === 'POSTED',
      }),
    ),
  );

  async function searchItems(query: string): Promise<LookupOption[]> {
    const hits = await api.items.search({ query, limit: 20 });
    return hits.map((h) => ({
      id: h.id,
      code: h.code,
      description: h.description,
      meta: h.make,
      on_hand: h.on_hand,
      price: h.selling_price,
    }));
  }

  async function pickItem(id: number, onHand?: number): Promise<void> {
    try {
      const item = await api.items.get(id);
      const index = await vm.addItem(item, onHand);
      await tick();
      grid?.focusCell(index, 'qty');
    } catch {
      toasts.show(t('grnDoc.itemFailed'), 'danger');
    }
  }

  function openItem(): void {
    if (vm.readOnly) return;
    itemOpen = true;
  }

  function openSupplier(): void {
    if (vm.readOnly) return;
    supplierOpen = true;
  }

  async function chooseSupplier(s: Supplier): Promise<void> {
    await vm.setSupplier(s);
  }

  function openExtras(): void {
    if (vm.readOnly || !draft) return;
    extras = draft.extra_costs.map((e) => ({ ...e }));
    extraOpen = true;
  }

  function addExtra(): void {
    extras = [...extras, { description: '', amount: 0, payable_to: 'SUPPLIER' }];
  }

  function removeExtra(index: number): void {
    extras = extras.filter((_, i) => i !== index);
  }

  async function applyExtras(): Promise<void> {
    if (!inputsReady()) return;
    await vm.setExtraCosts(extras.filter((e) => e.amount > 0));
    extraOpen = false;
  }

  async function post(): Promise<void> {
    if (!vm.canPost || !inputsReady()) return;
    const res = await vm.post();
    if (!res.ok) {
      if (res.reason === 'warnings') toasts.show(t('grnDoc.warnBeforePost'), 'warning');
      return;
    }
    tabs.setTitle(tabId, res.grn.number);
    tabs.setDirty(tabId, false);
    toasts.show(t('grnDoc.posted', { number: res.grn.number }), 'success');
    preview = await vm.preview('DOT_MATRIX');
  }

  async function acknowledgeAndPost(): Promise<void> {
    if (vm.warnings.length === 0 || !inputsReady()) return;
    vm.acknowledge();
    await post();
  }

  async function park(): Promise<void> {
    if (vm.readOnly || !inputsReady()) return;
    const ok = await vm.park();
    if (!ok) return;
    tabs.setDirty(tabId, false);
    toasts.show(t('grnDoc.parked'), 'success');
    tabs.close(tabId);
  }

  async function printFlow(): Promise<void> {
    if (!vm.posted) {
      toasts.show(t('grnDoc.printAfterPost'), 'warning');
      return;
    }
    preview = await vm.preview('DOT_MATRIX');
  }

  async function doPreview(kind: PrintKind): Promise<PrintPreviewResult> {
    const p = await vm.preview(kind);
    if (!p) throw new Error('preview failed');
    return p;
  }

  async function doPrint(kind: PrintKind): Promise<PrintPreviewResult> {
    const p = await vm.print(kind);
    if (!p) throw new Error('print failed');
    return p;
  }
</script>

{#if draft}
  <section class="grn" aria-label={t('screen.grn')}>
    <header class="head">
      <div class="field grow">
        <span class="th">{t('grnDoc.supplier')}</span>
        <button
          bind:this={supplierBtn}
          class="btn lookupbtn"
          disabled={vm.readOnly}
          onclick={openSupplier}
        >
          <span class:empty={draft.supplier_id === null}>
            {draft.supplier_name || t('grnDoc.chooseSupplier')}
          </span>
          {#if vm.supplier}
            <span class="bal num">{formatMoney(vm.supplier.balance)}</span>
          {/if}
          <kbd>F4</kbd>
        </button>
      </div>
      <div class="field">
        <span class="th">{t('grnDoc.invoiceNo')}</span>
        <input
          class="input mono"
          aria-label={t('grnDoc.invoiceNo')}
          disabled={vm.readOnly}
          value={draft.supplier_invoice_no}
          oninput={(e) => void vm.setField({ supplier_invoice_no: e.currentTarget.value })}
        />
      </div>
      <div class="field">
        <span class="th">{t('grnDoc.invoiceDate')}</span>
        <DateInput
          label={t('grnDoc.invoiceDate')}
          value={draft.supplier_invoice_date}
          {businessDate}
          disabled={vm.readOnly}
          onchange={(v) => void vm.setField({ supplier_invoice_date: v })}
        />
      </div>
      <div class="field">
        <span class="th">{t('grnDoc.paymentType')}</span>
        <select
          class="input"
          aria-label={t('grnDoc.paymentType')}
          disabled={vm.readOnly}
          value={draft.payment_type}
          onchange={(e) =>
            void vm.setField({ payment_type: e.currentTarget.value as 'CREDIT' | 'CASH' })}
        >
          <option value="CREDIT">{t('grnDoc.credit')}</option>
          <option value="CASH">{t('grnDoc.cash')}</option>
        </select>
      </div>
      <div class="field amount">
        <span class="th">{t('grnDoc.supplierInvoiceTotal')}</span>
        <MoneyInput
          label={t('grnDoc.supplierInvoiceTotal')}
          value={draft.supplier_invoice_total ?? 0}
          disabled={vm.readOnly}
          onchange={(v) => void vm.setInvoiceTotal(v)}
        />
      </div>
      <div class="field doc">
        <span class="th">{t('grnDoc.number')}</span>
        <span class="mono value">
          {vm.posted ? vm.posted.number : t('grnDoc.draftTag')}
          {#if vm.readOnly}<span class="pill posted">
              {vm.posted?.status === 'REVERSED' ? t('grnDoc.reversedTag') : t('grnDoc.postedTag')}
            </span>{/if}
        </span>
      </div>
    </header>

    <div class="body">
      <div class="left">
        <div class="addrow">
          {#if !vm.readOnly}
            <LookupField
              bind:this={lookup}
              label={t('grnDoc.itemLookup')}
              placeholder={t('grnDoc.itemPlaceholder')}
              search={searchItems}
              onpick={(o) => void pickItem(o.id, o.on_hand)}
              onfull={openItem}
            />
          {/if}
          {#if !vm.readOnly}
            <button class="btn" onclick={openItem}>{t('grnDoc.itemSearch')} <kbd>F3</kbd></button>
            <button class="btn" onclick={openExtras}>
              {t('grnDoc.extraCosts')} <kbd>Alt+X</kbd>
            </button>
          {/if}
        </div>

        <WarningBanner warnings={vm.warnings} onacknowledge={() => void acknowledgeAndPost()} />
        <ErrorPanel errors={vm.shownErrors} message={vm.error} />

        <div class="gridwrap">
          <GrnLineGrid
            bind:this={grid}
            lines={draft.lines}
            readonly={vm.readOnly}
            allowDecimals={(l) => vm.meta[l.item_id]?.unit_allows_decimals ?? false}
            onqty={(no, q) => void vm.setQty(no, q)}
            onprice={(no, p) => void vm.setPrice(no, p)}
            ondiscount={(no, bp) => void vm.setDiscount(no, bp)}
            onmargin={(no, bp) => void vm.setMargin(no, bp)}
            oninsert={openItem}
            ondelete={(no) => void vm.removeLine(no)}
            onend={() => lookup?.focus()}
          />
        </div>

        <label class="notes">
          <span class="th">{t('grnDoc.notes')}</span>
          <input
            class="input"
            aria-label={t('grnDoc.notes')}
            disabled={vm.readOnly}
            value={draft.notes}
            oninput={(e) => void vm.setField({ notes: e.currentTarget.value })}
          />
        </label>
      </div>

      <aside class="totals">
        <h2 class="th">{t('grnDoc.totals')}</h2>
        <dl>
          <div>
            <dt>{t('grnDoc.gross')}</dt>
            <dd class="num">{moneyOrDash(vm.totals?.gross)}</dd>
          </div>
          <div>
            <dt>{t('grnDoc.discTotal')}</dt>
            <dd class="num">{moneyOrDash(vm.totals?.discount_total, '−')}</dd>
          </div>
          <div>
            <dt>{t('grnDoc.net')}</dt>
            <dd class="num">{moneyOrDash(vm.totals?.net_total)}</dd>
          </div>
          <div>
            <dt>{t('grnDoc.extraTotal')}</dt>
            <dd class="num">{moneyOrDash(vm.totals?.extra_cost_total)}</dd>
          </div>
          <div>
            <dt>{t('grnDoc.tax')}</dt>
            <dd class="num">{moneyOrDash(vm.totals?.tax_total)}</dd>
          </div>
        </dl>
        <div class="net">
          <span class="th">{t('grnDoc.grandTotal')}</span>
          <span class="big num">{moneyOrDash(vm.totals?.grand_total)}</span>
        </div>
        <dl class="counts">
          <div>
            <dt>{t('grnDoc.items')}</dt>
            <dd class="num">{vm.totals?.item_count ?? 0}</dd>
          </div>
          <div>
            <dt>{t('grnDoc.qtyTotal')}</dt>
            <dd class="num">{formatQty(vm.totals?.qty_total ?? 0)}</dd>
          </div>
          {#if draft.supplier_invoice_total !== null}
            <div>
              <dt>{t('grnDoc.supplierTotal')}</dt>
              <dd class="num">{formatMoney(draft.supplier_invoice_total)}</dd>
            </div>
            <div>
              <dt>{t('grnDoc.difference')}</dt>
              <dd class="num" class:neg={(difference ?? 0) !== 0}>
                {formatMoney(difference ?? 0)}
              </dd>
            </div>
          {/if}
        </dl>
        <div class="actions">
          {#if !vm.readOnly}
            <button class="btn btn-primary pay" disabled={vm.busy} onclick={() => void post()}>
              {vm.busy ? t('common.wait') : t('grnDoc.post')} <kbd>F5</kbd>
            </button>
            <button class="btn" onclick={() => void park()}>
              {t('grnDoc.park')} <kbd>F6</kbd>
            </button>
          {/if}
          {#if canReturn}
            <button class="btn" onclick={() => (dialog = 'return')}>
              {t('grnDoc.return.open')} <kbd>Alt+R</kbd>
            </button>
          {/if}
          {#if canReverse}
            <button class="btn" onclick={() => (dialog = 'reverse')}>
              {t('form.reverse')} <kbd>Alt+V</kbd>
            </button>
          {/if}
          <button class="btn" onclick={() => void printFlow()}>
            {t('grnDoc.print')} <kbd>F8</kbd>
          </button>
        </div>
      </aside>
    </div>
  </section>
{:else}
  <p class="loading muted">{t('common.loading')}</p>
{/if}

{#if vm.posted && dialog === 'return'}
  <PurchaseReturnDialog
    grn={vm.posted}
    onclose={() => (dialog = null)}
    onposted={(p) => void returned(p)}
  />
{:else if vm.posted && dialog === 'reverse'}
  <ReasonDialog
    title={t('grnDoc.reverseTitle')}
    intro={t('grnDoc.reverseIntro', { number: vm.posted.number })}
    onsubmit={reverse}
    onclose={() => (dialog = null)}
  />
{/if}

{#if printed}
  <TextPrintDialog
    title={printed.number}
    content={printed.content}
    docType="PURCHASE_RETURN"
    docId={printed.id}
    onclose={() => (printed = null)}
  />
{/if}

{#if itemOpen}
  <ItemSearchModal
    onclose={() => (itemOpen = false)}
    onpick={(item: Item, onHand?: number) => void pickItem(item.id, onHand)}
  />
{/if}

{#if supplierOpen}
  <SupplierSearchModal
    onclose={() => (supplierOpen = false)}
    onpick={(s) => void chooseSupplier(s)}
  />
{/if}

{#if extraOpen}
  <Modal
    label={t('grnDoc.extraTitle')}
    width={620}
    onbackdrop={() => (extraOpen = false)}
    bindings={[
      { keys: 'escape', handler: () => (extraOpen = false), legend: 'legend.cancel' },
      { keys: 'f5', handler: () => void applyExtras(), legend: 'legend.save' },
    ]}
  >
    <div class="dialog">
      <h2>{t('grnDoc.extraTitle')}</h2>
      <table class="extras">
        <thead>
          <tr>
            <th>{t('grnDoc.extraDescription')}</th>
            <th class="num">{t('grnDoc.extraAmount')}</th>
            <th>{t('grnDoc.extraPayableTo')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each extras as extra, i (i)}
            <tr>
              <td>
                <input
                  class="input"
                  bind:value={extra.description}
                  aria-label={t('grnDoc.extraDescription')}
                />
              </td>
              <td class="num">
                <MoneyInput
                  label={t('grnDoc.extraAmount')}
                  value={extra.amount}
                  onchange={(v) => (extra.amount = v)}
                />
              </td>
              <td>
                <select
                  class="input"
                  bind:value={extra.payable_to}
                  aria-label={t('grnDoc.extraPayableTo')}
                >
                  <option value="SUPPLIER">{t('grnDoc.payable.SUPPLIER')}</option>
                  <option value="OTHER">{t('grnDoc.payable.OTHER')}</option>
                  <option value="CASH">{t('grnDoc.payable.CASH')}</option>
                </select>
              </td>
              <td>
                <button
                  class="btn"
                  onclick={() => removeExtra(i)}
                  aria-label={t('grnDoc.removeExtra')}
                >
                  ×
                </button>
              </td>
            </tr>
          {:else}
            <tr><td colspan="4" class="empty">{t('grnDoc.noExtras')}</td></tr>
          {/each}
        </tbody>
      </table>
      <div class="extra-actions">
        <button class="btn" onclick={addExtra}>+ {t('grnDoc.addExtra')}</button>
      </div>
      <div class="actions">
        <button class="btn" onclick={() => (extraOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" onclick={() => void applyExtras()}>
          {t('grnDoc.applyExtras')} <kbd>F5</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if preview}
  <PrintPreview
    {preview}
    onprint={doPrint}
    onpreview={doPreview}
    onclose={() => (preview = null)}
  />
{/if}

<style>
  .grn {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
    align-items: flex-end;
    padding: var(--sp-3) var(--sp-4);
    background: var(--surface);
    border-bottom: 1px solid var(--border);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .field.grow {
    flex: 1;
    min-width: 200px;
  }
  .field.amount {
    width: 140px;
  }
  .field.doc {
    margin-left: auto;
  }
  .value {
    height: var(--input-h);
    line-height: var(--input-h);
  }
  .lookupbtn {
    justify-content: space-between;
    min-width: 180px;
    max-width: 320px;
  }
  .lookupbtn > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty {
    color: var(--text-muted);
  }
  .bal {
    margin-left: auto;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .pill.posted {
    margin-left: var(--sp-2);
    padding: 0 6px;
    border-radius: 3px;
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4) var(--sp-4);
  }
  .left {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    gap: var(--sp-2);
  }
  .addrow {
    display: flex;
    gap: var(--sp-2);
  }
  .addrow :global(.lookup) {
    flex: 1;
  }
  .gridwrap {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .gridwrap :global(.grid) {
    flex: 1;
    max-height: 100%;
  }
  .notes {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .totals {
    display: flex;
    flex-direction: column;
    flex: none;
    width: 300px;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow-y: auto;
  }
  .totals h2 {
    margin-bottom: var(--sp-1);
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
  }
  dl > div {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
  }
  .net {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--border-strong);
    border-bottom: 1px solid var(--border-strong);
  }
  .big {
    font-size: var(--fs-total);
    font-weight: 650;
    line-height: 1.1;
  }
  .counts {
    font-size: var(--fs-small);
  }
  .neg {
    color: var(--danger);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: auto;
  }
  .actions .pay {
    min-height: 40px;
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  .dialog h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .extras {
    width: 100%;
    border-collapse: collapse;
  }
  .extras th,
  .extras td {
    padding: 2px var(--sp-1);
    text-align: left;
  }
  .extras .num {
    text-align: right;
    width: 130px;
  }
  .extra-actions {
    display: flex;
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
