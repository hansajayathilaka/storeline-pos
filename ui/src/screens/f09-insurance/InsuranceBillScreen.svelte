<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    InsuranceBillStatus,
    Item,
    RefData,
    SalesInvoice,
    Customer,
  } from '../../lib/api/types';
  import { formatDate, formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LineGrid from '../../lib/components/LineGrid.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import CustomerSearchModal from '../f06-sales/CustomerSearchModal.svelte';
  import ItemSearchModal from '../f06-sales/ItemSearchModal.svelte';
  import { insuranceKeys } from './insurance.keys';
  import { InsuranceState } from './insurance.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new InsuranceState(
    untrack(() => tab.state),
    session.businessDate,
  );

  const STATUSES: InsuranceBillStatus[] = ['DRAFT', 'ISSUED', 'CANCELLED'];
  const canSeeCost = $derived(session.can('items.view_cost'));
  const readOnly = $derived(!vm.editable);

  let refdata = $state.raw<RefData | null>(null);
  let queryEl: HTMLInputElement | undefined = $state();
  let itemOpen = $state(false);
  let customerOpen = $state(false);
  let printOpen = $state(false);
  let cancelOpen = $state(false);
  let cancelReason = $state('');
  let invoiceNo = $state('');
  let notice = $state('');

  onMount(() => {
    void api.refdata
      .list()
      .then((r) => (refdata = r))
      .catch(() => (refdata = null));
    if (vm.mode === 'list') void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      insuranceKeys({
        move: (d) => vm.setCursor(vm.cursor + d),
        open: () => {
          if (vm.mode === 'list') void openRow();
        },
        newBill: () => {
          if (vm.mode === 'list') vm.newBill(session.businessDate);
          else if (!readOnly) itemOpen = true;
        },
        refresh: () => {
          if (vm.mode === 'list') void vm.run();
        },
        addItem: () => {
          if (!readOnly) itemOpen = true;
        },
        save: () => void save(),
        issue: () => void issue(),
        print: () => void print(),
        cancelBill: () => openCancel(),
        revise: () => void revise(),
        customer: () => {
          if (!readOnly) customerOpen = true;
        },
        back: () => {
          if (vm.mode === 'edit') vm.backToList();
        },
      }),
    ),
  );

  function allowsDecimals(unit: string): boolean {
    return refdata?.units.find((u) => u.code === unit)?.allows_decimals ?? false;
  }

  async function openRow(): Promise<void> {
    await vm.open(vm.rows[vm.cursor]);
  }

  async function save(): Promise<void> {
    if (await vm.save()) toasts.show(t('insurance.saved'), 'success');
  }

  async function issue(): Promise<void> {
    if (readOnly) return;
    const yes = await ui.confirm(t('insurance.issueTitle'), t('insurance.issueQuestion'));
    if (!yes) return;
    if (await vm.issue())
      toasts.show(t('insurance.issued', { number: vm.bill?.number ?? '' }), 'success');
  }

  async function revise(): Promise<void> {
    if (!vm.bill?.can_revise) return;
    if (await vm.revise()) toasts.show(t('insurance.revised'), 'info');
  }

  async function print(): Promise<void> {
    if (!vm.bill) return;
    if (await vm.print()) {
      printOpen = true;
    }
  }

  function openCancel(): void {
    if (!vm.bill?.can_cancel) {
      notice = t('insurance.cannotCancel');
      return;
    }
    cancelReason = '';
    cancelOpen = true;
  }

  async function submitCancel(): Promise<void> {
    if (cancelReason.trim() === '') {
      notice = t('insurance.reasonRequired');
      return;
    }
    if (await vm.cancelBill(cancelReason.trim())) {
      cancelOpen = false;
      toasts.show(t('insurance.cancelled'), 'info');
    }
  }

  /** The invoice by its number (exact match), then a claim bill made from it. */
  async function fromInvoice(): Promise<void> {
    const no = invoiceNo.trim();
    if (no === '') {
      notice = t('insurance.invoiceRequired');
      return;
    }
    const found: SalesInvoice[] = await api.sales
      .search({ query: no, status: 'POSTED' })
      .catch(() => []);
    const invoice = found.find((i) => i.number === no);
    if (!invoice) {
      notice = t('insurance.invoiceNotFound', { number: no });
      return;
    }
    if (await vm.fromInvoice(invoice.id)) invoiceNo = '';
  }

  function pickItem(item: Item): void {
    vm.pick(item);
  }

  function pickCustomer(customer: Customer | null): void {
    vm.setCustomer(customer);
  }

  function statusKey(status: InsuranceBillStatus): string {
    return `insurance.status.${status}`;
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('insurance.title')}</h1>
      <p class="muted">{t(vm.mode === 'list' ? 'insurance.subtitle' : 'insurance.editSubtitle')}</p>
    </div>
    {#if vm.mode === 'edit' && vm.bill}
      <div class="meta">
        <span class="pill status">{t(statusKey(vm.bill.status))}</span>
        <span class="mono">{vm.bill.number ?? t('insurance.draft')}</span>
        {#if vm.bill.revision > 1}<span class="muted">
            {t('insurance.revision', { n: vm.bill.revision })}
          </span>{/if}
        <span class="muted">{t('insurance.printedCount', { n: vm.bill.printed_count })}</span>
      </div>
    {/if}
  </header>

  <ErrorPanel message={vm.error || notice} />

  {#if vm.mode === 'list'}
    <div class="filters">
      <label class="grow">
        <span class="th">{t('insurance.query')}</span>
        <input
          bind:this={queryEl}
          class="input"
          placeholder={t('insurance.queryPlaceholder')}
          bind:value={vm.filters.query}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void vm.run();
            }
          }}
        />
      </label>
      <label>
        <span class="th">{t('insurance.insurer')}</span>
        <input class="input" bind:value={vm.filters.insurer} onchange={() => void vm.run()} />
      </label>
      <label>
        <span class="th">{t('insurance.status')}</span>
        <select class="input" bind:value={vm.filters.status} onchange={() => void vm.run()}>
          <option value="ALL">{t('insurance.statusAll')}</option>
          {#each STATUSES as s (s)}
            <option value={s}>{t(statusKey(s))}</option>
          {/each}
        </select>
      </label>
      <label>
        <span class="th">{t('insurance.from')}</span>
        <input
          class="input"
          type="date"
          bind:value={vm.filters.from}
          onchange={() => void vm.run()}
        />
      </label>
      <label>
        <span class="th">{t('insurance.to')}</span>
        <input
          class="input"
          type="date"
          bind:value={vm.filters.to}
          onchange={() => void vm.run()}
        />
      </label>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
      <button class="btn btn-primary" onclick={() => vm.newBill(session.businessDate)}>
        {t('insurance.newBill')} <kbd>F3</kbd>
      </button>
    </div>

    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('insurance.number')}</th>
            <th>{t('insurance.status')}</th>
            <th>{t('insurance.date')}</th>
            <th>{t('insurance.claimant')}</th>
            <th>{t('insurance.insurer')}</th>
            <th>{t('insurance.claimNo')}</th>
            <th class="num">{t('insurance.net')}</th>
          </tr>
        </thead>
        <tbody>
          {#each vm.rows as row, i (row.id)}
            <tr
              class:cur={i === vm.cursor}
              onclick={() => {
                vm.setCursor(i);
                void openRow();
              }}
            >
              <td class="mono">{row.number ?? `${t('insurance.draft')} #${row.id}`}</td>
              <td>
                <span class="pill {row.status.toLowerCase()}">{t(statusKey(row.status))}</span>
              </td>
              <td>{formatDate(row.business_date)}</td>
              <td>{row.claimant_name}</td>
              <td>{row.insurer_name}</td>
              <td class="mono">{row.claim_no}</td>
              <td class="num mono">{formatMoney(row.net_total)}</td>
            </tr>
          {:else}
            <tr>
              <td colspan="7" class="empty">
                {vm.loading ? t('common.loading') : t('insurance.empty')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="muted hint">
      <kbd>↑↓</kbd>
      {t('legend.move')} · <kbd>Enter</kbd>
      {t('legend.open')} · <kbd>F3</kbd>
      {t('legend.newBill')}
    </p>
  {:else}
    {#if readOnly && vm.bill}
      <p class="banner" role="status">
        {vm.bill.status === 'CANCELLED'
          ? t('insurance.cancelledBanner', { reason: vm.bill.cancel_reason ?? '' })
          : t('insurance.issuedBanner')}
      </p>
    {/if}

    <div class="form">
      <div class="fieldgrid">
        <label>
          <span class="th">{t('insurance.businessDate')}</span>
          <input
            class="input"
            type="date"
            value={vm.header.business_date}
            disabled={readOnly}
            onchange={(e) =>
              vm.setHeader({ business_date: (e.currentTarget as HTMLInputElement).value })}
          />
        </label>
        <div class="customer">
          <span class="th">{t('insurance.customer')}</span>
          <span class="row">
            <span class="name">{vm.customerName || t('insurance.typedClaimant')}</span>
            <button class="btn" disabled={readOnly} onclick={() => (customerOpen = true)}>
              {t('legend.customerSearch')} <kbd>Ctrl+U</kbd>
            </button>
            {#if vm.header.customer_id !== null}
              <button class="btn ghost" disabled={readOnly} onclick={() => vm.setCustomer(null)}>
                {t('insurance.clearCustomer')}
              </button>
            {/if}
          </span>
        </div>
        {#each [['claimant_name', 'insurance.claimantName'], ['claimant_address', 'insurance.claimantAddress'], ['claimant_phone', 'insurance.claimantPhone'], ['insurer_name', 'insurance.insurerName'], ['policy_no', 'insurance.policyNo'], ['claim_no', 'insurance.claimNo'], ['vehicle_no', 'insurance.vehicleNo'], ['vehicle_model', 'insurance.vehicleModel']] as const as [field, label] (field)}
          <label>
            <span class="th">{t(label)}</span>
            <input
              class="input"
              value={vm.header[field]}
              disabled={readOnly ||
                (vm.header.customer_id !== null &&
                  (field === 'claimant_name' ||
                    field === 'claimant_address' ||
                    field === 'claimant_phone'))}
              oninput={(e) =>
                vm.setHeader({ [field]: (e.currentTarget as HTMLInputElement).value })}
            />
          </label>
        {/each}
        <label class="wide">
          <span class="th">{t('insurance.notes')}</span>
          <input
            class="input"
            value={vm.header.notes}
            disabled={readOnly}
            oninput={(e) => vm.setHeader({ notes: (e.currentTarget as HTMLInputElement).value })}
          />
        </label>
      </div>
      {#if !vm.bill}
        <div class="invoice-from">
          <label>
            <span class="th">{t('insurance.fromInvoice')}</span>
            <span class="row">
              <input
                class="input mono"
                bind:value={invoiceNo}
                placeholder={t('insurance.invoiceNoPlaceholder')}
              />
              <button class="btn" disabled={vm.busy} onclick={() => void fromInvoice()}>
                {t('insurance.makeFromInvoice')}
              </button>
            </span>
          </label>
        </div>
      {/if}
    </div>

    <div class="toolbar">
      <button class="btn" disabled={readOnly || vm.busy} onclick={() => (itemOpen = true)}>
        {t('insurance.addItem')} <kbd>F3</kbd>
      </button>
      <button class="btn" disabled={readOnly || vm.busy} onclick={() => void save()}>
        {t('insurance.save')} <kbd>F4</kbd>
      </button>
      <button class="btn" disabled={!vm.bill || readOnly || vm.busy} onclick={() => void issue()}>
        {t('insurance.issue')} <kbd>F6</kbd>
      </button>
      <button class="btn" disabled={!vm.bill || vm.busy} onclick={() => void print()}>
        {t('insurance.print')} <kbd>F8</kbd>
      </button>
      <button class="btn" disabled={!vm.bill?.can_revise || vm.busy} onclick={() => void revise()}>
        {t('insurance.revise')} <kbd>Alt+V</kbd>
      </button>
      <button class="btn" disabled={!vm.bill?.can_cancel || vm.busy} onclick={() => openCancel()}>
        {t('insurance.cancelBill')} <kbd>F7</kbd>
      </button>
      <span class="spacer"></span>
      <button class="btn" onclick={() => vm.backToList()}>
        {t('insurance.backToList')} <kbd>Esc</kbd>
      </button>
    </div>

    <div class="tablewrap lines">
      <LineGrid
        lines={vm.lines}
        meta={{}}
        {canSeeCost}
        allowDecimals={(l) => allowsDecimals(l.unit)}
        onqty={(no, q) => vm.patchLine(no, { qty: q })}
        onprice={(no, p) => vm.patchLine(no, { unit_price: p })}
        ondiscount={(no, bp, amt) => vm.patchLine(no, { discount_bp: bp, discount_amount: amt })}
        oninsert={() => (itemOpen = true)}
        ondelete={(no) => vm.removeLine(no)}
        onend={() => {}}
      />
    </div>
    <p class="totals">
      {t('insurance.gross')} <strong class="mono">{formatMoney(vm.bill?.gross ?? 0)}</strong>
      · {t('insurance.discount')}
      <strong class="mono">{formatMoney(vm.bill?.discount ?? 0)}</strong>
      · {t('insurance.net')} <strong class="mono">{formatMoney(vm.bill?.net_total ?? 0)}</strong>
      <span class="muted">
        {vm.dirty ? t('insurance.totalsAfterSave') : t('insurance.totalsFromBackend')}
      </span>
    </p>
  {/if}
</section>

{#if itemOpen}
  <ItemSearchModal onpick={(item) => pickItem(item)} onclose={() => (itemOpen = false)} />
{/if}

{#if customerOpen}
  <CustomerSearchModal onpick={(c) => pickCustomer(c)} onclose={() => (customerOpen = false)} />
{/if}

{#if printOpen && vm.printed}
  <Modal
    label={t('insurance.print')}
    width={720}
    onbackdrop={() => (printOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (printOpen = false), legend: 'legend.close' }]}
  >
    <div class="dialog">
      <h2>{t('insurance.printTitle', { n: vm.printed.copy_no })}</h2>
      <pre class="doc">{vm.printed.content}</pre>
      <div class="actions">
        <button class="btn btn-primary" onclick={() => (printOpen = false)}>
          {t('legend.close')} <kbd>Esc</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if cancelOpen}
  <Modal
    label={t('insurance.cancelBill')}
    width={460}
    onbackdrop={() => (cancelOpen = false)}
    bindings={[{ keys: 'escape', handler: () => (cancelOpen = false), legend: 'legend.cancel' }]}
  >
    <div class="dialog">
      <h2>{t('insurance.cancelTitle')}</h2>
      <input
        class="input"
        data-autofocus
        aria-label={t('insurance.cancelReason')}
        placeholder={t('insurance.cancelReasonPlaceholder')}
        bind:value={cancelReason}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void submitCancel();
          }
        }}
      />
      <div class="actions">
        <button class="btn" onclick={() => (cancelOpen = false)}>{t('common.cancel')}</button>
        <button class="btn btn-primary" onclick={() => void submitCancel()}>
          {t('insurance.cancelBill')} <kbd>Enter</kbd>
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
    font-size: calc(22px * var(--fs-scale));
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .meta,
  .row,
  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .spacer {
    flex: 1;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex: 1 1 130px;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 2 1 220px;
  }
  .fieldgrid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-2) var(--sp-3);
  }
  .fieldgrid label,
  .customer,
  .invoice-from label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fieldgrid .wide {
    grid-column: 1 / -1;
  }
  .customer .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .banner {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .tablewrap.lines {
    flex: 1 1 auto;
    min-height: 160px;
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
  }
  tr.cur {
    background: var(--focus-fill);
  }
  tbody tr {
    cursor: pointer;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .totals {
    margin: 0;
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
  .doc {
    max-height: 420px;
    overflow: auto;
    margin: 0;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-family: var(--font-mono, monospace);
    font-size: calc(12px * var(--fs-scale));
    background: var(--surface);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
