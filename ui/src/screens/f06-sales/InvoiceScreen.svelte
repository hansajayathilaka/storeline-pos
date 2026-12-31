<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    Customer,
    InvoiceDraft,
    Mechanic,
    PrintKind,
    PrintPreviewResult,
    SalesInvoice,
  } from '../../lib/api/types';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { itemMeta } from '../../lib/catalog/vehicles';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import DiscountInput from '../../lib/components/DiscountInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LineGrid from '../../lib/components/LineGrid.svelte';
  import LookupField, { type LookupOption } from '../../lib/components/LookupField.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import WarningBanner from '../../lib/components/WarningBanner.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { tabs } from '../../lib/shell/tabs.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import MechanicDialog from '../f15-mechanics/MechanicDialog.svelte';
  import CustomerSearchModal from './CustomerSearchModal.svelte';
  import { invoiceKeys } from './invoice.keys';
  import { InvoiceState } from './invoice.state.svelte';
  import ItemSearchModal from './ItemSearchModal.svelte';
  import PaymentDialog from './PaymentDialog.svelte';

  let { tab }: ScreenProps = $props();
  const tabId = untrack(() => tab.id);
  const tabState = untrack(() => tab.state);
  const tabParams = untrack(() => tab.params);

  // Resume a parked draft handed over by the drafts screen before the state reads the tab.
  if (!tabState.draft && tabParams.draft) {
    tabState.draft = JSON.parse(JSON.stringify(tabParams.draft)) as InvoiceDraft;
    tabState.client_request_id =
      (tabParams.client_request_id as string | undefined) ??
      (tabParams.draft as { draft_id?: string }).draft_id;
  }

  const invoice = new InvoiceState(tabState, () => {
    tabs.setDirty(tabId, invoice.isDirty);
    tabs.persist();
  });
  invoice.hydratePermissions(session.permissions);

  let itemOpen = $state(false);
  let customerOpen = $state(false);
  let mechanicOpen = $state(false);
  let mechanicNew = $state(false);
  let paymentOpen = $state(false);
  let approvalOpen = $state(false);
  let preview = $state.raw<PrintPreviewResult | null>(null);
  let printFlow = $state(false);
  interface Focusable {
    focus: () => void;
  }
  interface GridHandle {
    focusCell: (index: number, col?: 'qty' | 'price' | 'disc') => void;
  }
  let lookup = $state<Focusable>();
  let grid = $state<GridHandle>();
  let vehicleEl: HTMLInputElement | undefined = $state();
  let notesEl: HTMLInputElement | undefined = $state();
  let discountBox: HTMLElement | undefined = $state();
  let mechanics = $state.raw<Mechanic[]>([]);
  let mechQuery = $state('');
  let mechIndex = $state(0);

  const draft = $derived(invoice.draft);
  const focused = $derived(
    draft && draft.lines.length > 0
      ? draft.lines[Math.min(invoice.focusedLine, draft.lines.length - 1)]
      : undefined,
  );
  const focusedMeta = $derived(focused ? (invoice.meta[focused.item_id] ?? {}) : {});
  const mechanic = $derived(invoice.mechanic);
  // A parked draft keeps showing what was recorded on it before the module was switched off.
  let recorded = $state({ mechanic: false, vehicle: false });
  const showMechanic = $derived(moduleOn('mechanics') || recorded.mechanic);
  const showVehicle = $derived(moduleOn('vehicles') || recorded.vehicle);
  const approvalAction = $derived(invoice.approval?.action ?? 'sales.invoice.price_below_cost');
  const approvalLabel = $derived(
    approvalAction === 'sales.invoice.discount_above_max'
      ? t('approval.action.discountAboveMax')
      : approvalAction === 'stock.adjust.approve'
        ? t('approval.action.negativeStock')
        : t('approval.action.priceBelowCost'),
  );
  const filteredMechanics = $derived(
    mechanics.filter((m) =>
      `${m.code} ${m.name} ${m.garage_name} ${m.mobile}`
        .toLowerCase()
        .includes(mechQuery.trim().toLowerCase()),
    ),
  );

  onMount(() => {
    tabs.setTitle(tab.id, `${t('screen.invoice')} · NEW`);
    void invoice.init().then(() => {
      // Resuming this draft from the drafts list then returns to this tab, not to a second copy.
      if (invoice.draft) tabs.setDocument(tabId, invoice.draft.draft_id);
      recorded = {
        mechanic: (invoice.draft?.mechanic_id ?? null) !== null,
        vehicle: (invoice.draft?.vehicle_no ?? '') !== '',
      };
      tabs.setTitle(
        tab.id,
        tab.params.draft ? t('screen.invoice') : `${t('screen.invoice')} · NEW`,
      );
      // Focus the item lookup on a new invoice, unless the user has moved on (a dialog or the command
      // palette is open): the draft can finish loading after they pressed Ctrl+K.
      if (!tab.params.draft)
        queueMicrotask(() => {
          if (!document.querySelector('[role="dialog"]')) lookup?.focus();
        });
    });
  });

  $effect(() =>
    keys.mount(
      'screen',
      invoiceKeys({
        item: () => void openItem(),
        customer: () => void openCustomer(),
        pay: () => void openPayment(),
        park: () => void park(),
        reprint: () => void reprintLast(),
        mechanic: showMechanic ? () => void openMechanic() : undefined,
        salesperson: () => toasts.show(t('invoice.salespersonFixed'), 'info'),
        vehicle: showVehicle ? () => vehicleEl?.focus() : undefined,
        discount: () => discountBox?.querySelector<HTMLInputElement>('input')?.focus(),
        notes: () => notesEl?.focus(),
        acknowledge: () => invoice.acknowledge(),
      }),
    ),
  );

  async function searchItems(query: string): Promise<LookupOption[]> {
    const hits = await api.items.search({ query, limit: 20 });
    return hits.map((h) => ({
      id: h.id,
      code: h.code,
      description: h.description,
      meta: itemMeta(h, moduleOn('vehicles')),
      on_hand: h.on_hand,
      price: h.selling_price,
    }));
  }

  async function pickItem(option: LookupOption): Promise<void> {
    try {
      const item = await api.items.get(option.id);
      const index = await invoice.addItem(item, option.on_hand);
      await tick();
      grid?.focusCell(index, 'qty');
    } catch {
      toasts.show(t('invoice.itemFailed'), 'danger');
    }
  }

  function openItem(): void {
    itemOpen = true;
  }

  function openCustomer(): void {
    customerOpen = true;
  }

  async function pickCustomer(customer: Customer | null): Promise<void> {
    await invoice.setCustomer(customer);
  }

  async function openMechanic(): Promise<void> {
    if (mechanics.length === 0) {
      try {
        mechanics = await api.mechanics.list();
      } catch {
        mechanics = [];
      }
    }
    mechQuery = '';
    mechIndex = 0;
    mechanicOpen = true;
  }

  async function chooseMechanic(m: Mechanic | null): Promise<void> {
    await invoice.setMechanic(m);
    mechanicOpen = false;
  }

  async function openPayment(): Promise<void> {
    if (!inputsReady()) return;
    // The dialog pre-fills cash from the totals, so they must be current.
    await invoice.settle();
    if (invoice.approval) {
      approvalOpen = true;
      return;
    }
    paymentOpen = true;
  }

  async function park(): Promise<void> {
    if (!inputsReady()) return;
    const ok = await invoice.park();
    if (!ok) return;
    tabs.setDirty(tab.id, false);
    toasts.show(t('invoice.parked'), 'success');
    tabs.close(tab.id);
  }

  async function reprintLast(): Promise<void> {
    const p = await invoice.reprintLast();
    if (!p) {
      toasts.show(t('invoice.noInvoices'), 'warning');
      return;
    }
    printFlow = false;
    preview = p;
  }

  async function onPosted(posted: SalesInvoice): Promise<void> {
    paymentOpen = false;
    tabs.setTitle(tab.id, posted.number);
    tabs.setDirty(tab.id, false);
    toasts.show(t('invoice.saved', { number: posted.number }), 'success');
    const p = await invoice.print('DOT_MATRIX');
    if (p) {
      printFlow = true;
      preview = p;
    } else {
      toasts.show(t('invoice.savedNotPrinted', { number: posted.number }), 'warning');
      await startNew();
    }
  }

  async function startNew(): Promise<void> {
    tabs.close(tab.id);
    await openScreen('sales.invoice.new');
  }

  function closePreview(): void {
    preview = null;
    if (printFlow) {
      printFlow = false;
      void startNew();
    }
  }

  async function doPrint(kind: PrintKind): Promise<PrintPreviewResult> {
    const p = await invoice.print(kind);
    if (!p) throw new Error('print failed');
    return p;
  }

  async function doPreview(kind: PrintKind): Promise<PrintPreviewResult> {
    const p = await invoice.preview(kind);
    if (!p) throw new Error('preview failed');
    return p;
  }

  function approved(token: string): void {
    approvalOpen = false;
    invoice.applyApproval(token);
    void openPayment();
  }

  async function mechanicAdded(m: Mechanic): Promise<void> {
    mechanicNew = false;
    mechanics = [...mechanics, m];
    await chooseMechanic(m);
  }

  function mechKey(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      mechIndex = (mechIndex + 1) % (filteredMechanics.length + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      mechIndex = (mechIndex - 1 + filteredMechanics.length + 1) % (filteredMechanics.length + 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void chooseMechanic(mechIndex === 0 ? null : (filteredMechanics[mechIndex - 1] ?? null));
    }
  }
</script>

{#if draft}
  <section class="invoice" aria-label={t('screen.invoice')}>
    <header class="head">
      <div class="field">
        <span class="th">{t('invoice.date')}</span>
        <span class="mono value">{formatDate(draft.business_date)}</span>
      </div>
      <div class="field grow">
        <span class="th">{t('invoice.customer')}</span>
        <button class="btn lookupbtn" onclick={openCustomer}>
          <span class:walkin={draft.customer_id === null}>
            {draft.customer_id === null ? t('invoice.walkIn') : draft.customer_name}
          </span>
          {#if invoice.customer?.balance}
            <span class="bal num">{formatMoney(invoice.customer.balance)}</span>
          {/if}
          <kbd>F4</kbd>
        </button>
      </div>
      <div class="field">
        <span class="th">{t('invoice.salesperson')}</span>
        <span class="value">{session.user?.full_name}</span>
      </div>
      {#if showMechanic}<div class="field">
          <span class="th">{t('invoice.mechanic')}</span>
          <button class="btn lookupbtn" onclick={() => void openMechanic()}>
            {mechanic ? `${mechanic.code} ${mechanic.name}` : t('invoice.none')}
            <kbd>Alt+M</kbd>
          </button>
        </div>{/if}
      {#if showVehicle}<div class="field">
          <span class="th">{t('invoice.vehicle')}</span>
          <input
            bind:this={vehicleEl}
            class="input mono"
            value={draft.vehicle_no}
            aria-label={t('invoice.vehicle')}
            oninput={(e) => void invoice.setVehicle((e.currentTarget as HTMLInputElement).value)}
          />
        </div>{/if}
    </header>

    <div class="body">
      <div class="left">
        <div class="addrow">
          <LookupField
            bind:this={lookup}
            label={t('invoice.itemLookup')}
            placeholder={t('invoice.itemPlaceholder')}
            search={searchItems}
            onpick={(o) => void pickItem(o)}
            onfull={openItem}
          />
          <button class="btn" onclick={openItem}>
            {t('invoice.itemSearch')} <kbd>F3</kbd>
          </button>
        </div>

        <WarningBanner
          warnings={invoice.pendingWarnings}
          itemCode={(id) => invoice.itemCode(id)}
          onacknowledge={() => invoice.acknowledge()}
        />
        <ErrorPanel errors={invoice.errors} message={invoice.error} />

        <div class="gridwrap">
          <LineGrid
            bind:this={grid}
            lines={draft.lines}
            meta={invoice.meta}
            canSeeCost={invoice.canSeeCost}
            allowDecimals={(l) => invoice.meta[l.item_id]?.unit_allows_decimals ?? false}
            onqty={(no, q) => void invoice.setQty(no, q)}
            onprice={(no, p) => void invoice.setPrice(no, p)}
            ondiscount={(no, bp, amt) => void invoice.setDiscount(no, bp, amt)}
            oninsert={() => openItem()}
            ondelete={(no) => void invoice.removeLine(no)}
            onend={() => lookup?.focus()}
            onfocusrow={(i) => (invoice.focusedLine = i)}
          />
        </div>

        <div class="info">
          {#if focused}
            <span class="icode mono">{focused.item_code}</span>
            <span>
              {t('invoice.onHand')} <b class="num">{formatQty(focusedMeta.on_hand ?? 0)}</b>
            </span>
            <span>{t('invoice.bin')} <b class="mono">{focusedMeta.bin || '—'}</b></span>
            <span>{t('invoice.price')} <b class="num">{formatMoney(focused.unit_price)}</b></span>
            {#if invoice.canSeeCost}
              <span>
                {t('invoice.cost')} <b class="num">{formatMoney(focusedMeta.last_cost ?? 0)}</b>
              </span>
              <span>
                {t('invoice.margin')}
                <b class="num">{((focusedMeta.margin_bp ?? 0) / 100).toFixed(2)}%</b>
              </span>
            {/if}
          {:else}
            <span class="muted">{t('invoice.infoHint')}</span>
          {/if}
        </div>

        <div class="notesrow">
          <label class="notes">
            <span class="th">{t('invoice.notes')}</span>
            <input
              bind:this={notesEl}
              class="input"
              value={draft.notes}
              aria-label={t('invoice.notes')}
              oninput={(e) => void invoice.setNotes((e.currentTarget as HTMLInputElement).value)}
            />
          </label>
          <span class="muted hint">
            <kbd>F3</kbd>
            {t('invoice.hintItem')} · <kbd>F5</kbd>
            {t('invoice.hintPay')} · <kbd>F6</kbd>
            {t('invoice.hintPark')}
          </span>
        </div>
      </div>

      <aside class="totals">
        <h2 class="th">{t('invoice.totals')}</h2>
        <dl>
          <div>
            <dt>{t('invoice.gross')}</dt>
            <dd class="num">{formatMoney(invoice.totals?.gross ?? 0)}</dd>
          </div>
          <div>
            <dt>{t('invoice.lineDiscounts')}</dt>
            <dd class="num">−{formatMoney(invoice.totals?.line_discount_total ?? 0)}</dd>
          </div>
          <div class="discrow" bind:this={discountBox}>
            <dt>{t('invoice.invoiceDiscount')} <kbd>Alt+D</kbd></dt>
            <dd>
              <DiscountInput
                label={t('invoice.invoiceDiscount')}
                bp={draft.invoice_discount_bp}
                amount={draft.invoice_discount_amount}
                onchange={(bp, amount) => void invoice.setInvoiceDiscount(bp, amount)}
              />
            </dd>
          </div>
          <div>
            <dt>{t('invoice.tax')}</dt>
            <dd class="num">{formatMoney(invoice.totals?.tax_total ?? 0)}</dd>
          </div>
          <div>
            <dt>{t('invoice.rounding')}</dt>
            <dd class="num">{formatMoney(invoice.totals?.rounding ?? 0)}</dd>
          </div>
        </dl>
        <div class="net">
          <span class="th">{t('invoice.netTotal')}</span>
          <span class="big num">{formatMoney(invoice.totals?.net_total ?? 0)}</span>
        </div>
        <dl class="counts">
          <div>
            <dt>{t('invoice.items')}</dt>
            <dd class="num">{invoice.totals?.item_count ?? 0}</dd>
          </div>
          <div>
            <dt>{t('invoice.qty')}</dt>
            <dd class="num">{formatQty(invoice.totals?.qty_total ?? 0)}</dd>
          </div>
          {#if invoice.canSeeCost && invoice.totals?.profit !== undefined}
            <div>
              <dt>{t('invoice.profit')}</dt>
              <dd class="num">{formatMoney(invoice.totals.profit ?? 0)}</dd>
            </div>
            <div>
              <dt>{t('invoice.marginPct')}</dt>
              <dd class="num">{((invoice.totals.margin_bp ?? 0) / 100).toFixed(2)}%</dd>
            </div>
          {/if}
        </dl>
        <div class="actions">
          <button class="btn btn-primary pay" onclick={() => void openPayment()}>
            {t('invoice.pay')} <kbd>F5</kbd>
          </button>
          <button class="btn" onclick={() => void park()}>{t('invoice.park')} <kbd>F6</kbd></button>
          <button class="btn" onclick={() => void reprintLast()}>
            {t('invoice.reprint')} <kbd>F8</kbd>
          </button>
        </div>
      </aside>
    </div>
  </section>
{:else}
  <p class="loading muted">{t('common.loading')}</p>
{/if}

{#if itemOpen}
  <ItemSearchModal
    onclose={() => (itemOpen = false)}
    onpick={(item, onHand) => {
      void tick().then(async () => {
        const index = await invoice.addItem(item, onHand);
        await tick();
        grid?.focusCell(index, 'qty');
      });
    }}
  />
{/if}

{#if customerOpen}
  <CustomerSearchModal
    onclose={() => (customerOpen = false)}
    onpick={(c) => void pickCustomer(c)}
  />
{/if}

{#if mechanicOpen}
  <Modal
    label={t('invoice.mechanic')}
    width={520}
    top
    onbackdrop={() => (mechanicOpen = false)}
    bindings={[
      { keys: 'escape', handler: () => (mechanicOpen = false), legend: 'legend.close' },
      ...(session.can('mechanics.manage')
        ? [{ keys: 'insert', handler: () => (mechanicNew = true), legend: 'legend.new' }]
        : []),
    ]}
  >
    <div class="mech">
      <h2>{t('invoice.mechanic')}</h2>
      <input
        class="input mono"
        data-autofocus
        aria-label={t('invoice.mechanicSearch')}
        placeholder={t('invoice.mechanicSearch')}
        bind:value={mechQuery}
        oninput={() => (mechIndex = 0)}
        onkeydown={mechKey}
      />
      <div class="mechlist" role="listbox" aria-label={t('invoice.mechanic')}>
        <button
          class="mrow"
          class:sel={mechIndex === 0}
          role="option"
          aria-selected={mechIndex === 0}
          onclick={() => void chooseMechanic(null)}
        >
          {t('invoice.none')}
        </button>
        {#each filteredMechanics as m, i (m.id)}
          <button
            class="mrow"
            class:sel={mechIndex === i + 1}
            role="option"
            aria-selected={mechIndex === i + 1}
            onclick={() => void chooseMechanic(m)}
          >
            <span class="mono">{m.code}</span>
            <span>{m.name}</span>
            <span class="muted">{m.garage_name}</span>
          </button>
        {/each}
      </div>
      {#if session.can('mechanics.manage')}
        <button class="btn" onclick={() => (mechanicNew = true)}>
          {t('mech.new')} <kbd>Ins</kbd>
        </button>
      {/if}
    </div>
  </Modal>
{/if}

{#if mechanicNew}
  <MechanicDialog onsaved={(m) => void mechanicAdded(m)} onclose={() => (mechanicNew = false)} />
{/if}

{#if paymentOpen}
  <PaymentDialog
    {invoice}
    onclose={() => (paymentOpen = false)}
    onposted={(posted) => void onPosted(posted)}
    onapproval={() => (approvalOpen = true)}
  />
{/if}

{#if approvalOpen}
  <ApprovalDialog
    action={approvalAction}
    actionLabel={approvalLabel}
    details={invoice.approval && approvalAction === 'sales.invoice.price_below_cost'
      ? `${invoice.approval.item} ${formatMoney(invoice.approval.price)} / ${formatMoney(invoice.approval.floor)}`
      : ''}
    onapproved={approved}
    onclose={() => {
      approvalOpen = false;
      invoice.clearApproval();
    }}
  />
{/if}

{#if preview}
  <PrintPreview {preview} onprint={doPrint} onpreview={doPreview} onclose={closePreview} />
{/if}

<style>
  .invoice {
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
    min-width: 220px;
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
  .walkin {
    color: var(--text-muted);
  }
  .bal {
    margin-left: auto;
    color: var(--text-muted);
    font-size: var(--fs-xs);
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
  .info {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-4);
    align-items: center;
    min-height: 32px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: var(--fs-small);
    color: var(--text-muted);
  }
  .icode {
    font-weight: 700;
    color: var(--text);
  }
  .notesrow {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .notes {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }
  .hint {
    font-size: var(--fs-xs);
    padding-bottom: 6px;
    white-space: nowrap;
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
  .discrow dd {
    width: 140px;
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
  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: auto;
  }
  .actions .pay {
    min-height: 40px;
  }
  .mech {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
  }
  .mech h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .mechlist {
    display: flex;
    flex-direction: column;
    max-height: 340px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .mrow {
    display: grid;
    grid-template-columns: 64px 1fr auto;
    gap: var(--sp-2);
    align-items: center;
    min-height: 30px;
    padding: 2px var(--sp-3);
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .mrow.sel {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
