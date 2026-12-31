<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type {
    FitmentInput,
    ItemCard,
    RefData,
    RefListEntry,
    RefListKind,
    Supplier,
  } from '../../lib/api/types';
  import { vehicleValue } from '../../lib/catalog/vehicles';
  import { formatDate, formatMoney, formatQty } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { lineTaxCodeChoices } from '../../lib/tax/partyTax';
  import { taxFields } from '../../lib/tax/taxFields.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { tabs } from '../../lib/shell/tabs.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import QuickAdd from './QuickAdd.svelte';
  import VehiclePicker from './VehiclePicker.svelte';
  import { itemCardKeys } from './card.keys';
  import { ItemCardState } from './card.state.svelte';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const itemId = Number(params.id ?? 0);
  const vm = new ItemCardState(itemId);

  const canEdit = $derived(session.can('items.edit'));
  const canPrice = $derived(session.can('items.edit_price'));
  const canSeeCost = $derived(session.can('items.view_cost'));
  const card = $derived(vm.card);
  const showVehicles = $derived(moduleOn('vehicles'));

  type TabName = 'general' | 'pricing' | 'stock' | 'fitments' | 'barcodes';
  const TABS: TabName[] = ['general', 'pricing', 'stock', 'fitments', 'barcodes'];
  let activeTab = $state<TabName>('general');
  let refdata = $state.raw<RefData | null>(null);
  let suppliers = $state.raw<Supplier[]>([]);

  let fCode = $state('');
  let fPartNo = $state('');
  let fDescription = $state('');
  let fMake = $state<number | null>(null);
  let fCategory = $state<number | null>(null);
  let fVehicles = $state.raw<FitmentInput[]>([]);
  let quickAdd = $state<RefListKind | null>(null);
  let fUnit = $state('Nos');
  let fDecimals = $state(false);
  let fStock = $state(true);
  let fBin = $state('');
  let fActive = $state(true);
  let fSelling = $state(0);
  let fMin = $state(0);
  let fReorder = $state(0);
  let fReorderQty = $state(0);
  let fSupplier = $state<number | null>(null);
  let fTaxCode = $state<number | null>(null);

  onMount(() => {
    void Promise.all([
      loadRefdata(),
      api.suppliers
        .search({ query: '', limit: 200 })
        .then((s) => (suppliers = s))
        .catch(() => (suppliers = [])),
      taxFields.load(),
      vm.load(),
    ]).then(() => {
      if (vm.card) {
        populate(vm.card);
        tabs.setTitle(tab.id, `${vm.card.item.code} · ${vm.card.item.description}`);
      }
    });
  });

  $effect(() =>
    keys.mount(
      'screen',
      itemCardKeys({
        save: () => void save(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
        refresh: () => void vm.load().then(() => vm.card && populate(vm.card)),
        // Only on the Barcodes tab, so the key never adds a code the user cannot see.
        barcode: canEdit && activeTab === 'barcodes' ? () => void generateBarcode() : undefined,
      }),
    ),
  );

  async function loadRefdata(): Promise<void> {
    try {
      refdata = await api.refdata.list();
    } catch {
      refdata = null;
    }
  }

  async function added(entry: RefListEntry): Promise<void> {
    quickAdd = null;
    await loadRefdata();
    if (entry.kind === 'MAKE') fMake = entry.id;
    if (entry.kind === 'CATEGORY') fCategory = entry.id;
    if (entry.kind === 'VEHICLE_MODEL' && entry.brand_id !== null)
      fVehicles = [
        ...fVehicles.filter((f) => !f.is_universal),
        { brand_id: entry.brand_id, model_id: entry.id, is_universal: false },
      ];
  }

  const vehicleKeys = (list: FitmentInput[]): string => list.map(vehicleValue).join();

  function populate(c: ItemCard): void {
    const i = c.item;
    fCode = i.code;
    fPartNo = i.part_no;
    fDescription = i.description;
    fMake = i.make_id;
    fCategory = i.category_id;
    fVehicles = i.fitments.map(({ brand_id, model_id, is_universal }) => ({
      brand_id,
      model_id,
      is_universal,
    }));
    fUnit = i.unit;
    fDecimals = i.unit_allows_decimals;
    fStock = i.is_stock;
    fBin = i.bin_location;
    fActive = i.is_active;
    fSelling = i.selling_price;
    fMin = i.min_price ?? 0;
    fReorder = i.reorder_level;
    fReorderQty = i.reorder_qty;
    fSupplier = i.preferred_supplier_id;
    fTaxCode = i.tax_code_id ?? null;
  }

  async function save(): Promise<void> {
    if (!canEdit || !card || !inputsReady()) return;
    if (fCode.trim() === '' || fDescription.trim() === '') {
      toasts.show(t('catalog.createRequired'), 'warning');
      return;
    }
    const error = await vm.update({
      id: itemId,
      code: fCode.trim(),
      part_no: fPartNo.trim(),
      description: fDescription.trim(),
      // Sent only when changed, so a deactivated make or category does not block other edits.
      make_id: fMake !== card.item.make_id ? fMake : undefined,
      category_id: fCategory !== card.item.category_id ? (fCategory ?? undefined) : undefined,
      // Sent only when changed: an update without vehicles leaves them as they are (F04-BR-010).
      fitments: vehicleKeys(fVehicles) !== vehicleKeys(card.item.fitments) ? fVehicles : undefined,
      unit: fUnit,
      unit_allows_decimals: fDecimals,
      is_stock: fStock,
      bin_location: fBin.trim(),
      selling_price: fSelling,
      min_price: fMin > 0 ? fMin : null,
      reorder_level: fReorder,
      reorder_qty: fReorderQty,
      preferred_supplier_id: fSupplier,
      // Sent only when changed: items_update refuses an inactive code on any change to the item.
      tax_code_id: fTaxCode !== card.item.tax_code_id ? (fTaxCode ?? undefined) : undefined,
      is_active: fActive,
      row_version: card.item.row_version,
    });
    if (error) {
      toasts.show(error, 'danger');
      return;
    }
    if (vm.card) populate(vm.card);
    toasts.show(t('catalog.saved'), 'success');
  }

  async function generateBarcode(): Promise<void> {
    if (vm.busy) return;
    const barcode = await vm.generateBarcode();
    if (barcode === null) toasts.show(vm.error, 'danger');
    else toasts.show(t('catalog.barcodeReady', { barcode }), 'success');
  }
</script>

<section class="card">
  <header>
    <div>
      <h1>{card ? `${card.item.code} · ${card.item.description}` : t('common.loading')}</h1>
      <p class="muted">
        {#if card}
          {card.item.make} · {card.item.category || '—'}
          {#if card.item.is_active === false}<span class="pill off">
              {t('catalog.inactive')}
            </span>{/if}
        {/if}
      </p>
    </div>
    <div class="actions">
      {#if canEdit}
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void save()}>
          {vm.busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
        </button>
      {/if}
      <button class="btn" onclick={() => void vm.load().then(() => vm.card && populate(vm.card))}>
        {t('common.refresh')} <kbd>Alt+R</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={vm.error} />

  {#if card}
    <div class="body">
      <div class="form">
        <div class="tabs" role="tablist" aria-label={t('catalog.tabs')}>
          {#each TABS as key (key)}
            <button
              class="tab"
              class:sel={activeTab === key}
              role="tab"
              aria-selected={activeTab === key}
              onclick={() => (activeTab = key)}
            >
              {t(`catalog.tab.${key}`)}
            </button>
          {/each}
        </div>

        {#if activeTab === 'general'}
          <div class="grid">
            <label>
              <span class="th">{t('catalog.col.code')}</span>
              <input class="input mono" bind:value={fCode} disabled={!canEdit} />
            </label>
            <label>
              <span class="th">{t('catalog.partNo')}</span>
              <input class="input mono" bind:value={fPartNo} disabled={!canEdit} />
            </label>
            <label class="span2">
              <span class="th">{t('catalog.col.description')}</span>
              <input class="input" bind:value={fDescription} disabled={!canEdit} />
            </label>
            <label>
              <span class="th">{t('catalog.make')}</span>
              <select class="input" bind:value={fMake} disabled={!canEdit}>
                <option value={null}>—</option>
                {#if card.item.make_id !== null && !refdata?.makes.some((m) => m.id === card.item.make_id)}
                  <option value={card.item.make_id}>
                    {card.item.make} ({t('catalog.inactive')})
                  </option>
                {/if}
                {#each refdata?.makes ?? [] as m (m.id)}<option value={m.id}>
                    {m.name}
                  </option>{/each}
              </select>
            </label>
            <label>
              <span class="th">{t('catalog.category')}</span>
              <select class="input" bind:value={fCategory} disabled={!canEdit}>
                {#if fCategory === null}<option value={null}>—</option>{/if}
                {#if card.item.category_id !== null && !refdata?.categories.some((c) => c.id === card.item.category_id)}
                  <option value={card.item.category_id}>
                    {card.item.category} ({t('catalog.inactive')})
                  </option>
                {/if}
                {#each refdata?.categories ?? [] as c (c.id)}<option value={c.id}>
                    {c.name}
                  </option>{/each}
              </select>
            </label>
            {#if canEdit}
              <div class="span2 quick">
                <button type="button" class="btn" onclick={() => (quickAdd = 'CATEGORY')}>
                  {t('reflist.add.CATEGORY')}
                </button>
                <button type="button" class="btn" onclick={() => (quickAdd = 'MAKE')}>
                  {t('reflist.add.MAKE')}
                </button>
                {#if showVehicles}<button
                    type="button"
                    class="btn"
                    onclick={() => (quickAdd = 'VEHICLE_MODEL')}
                  >
                    {t('reflist.add.VEHICLE_MODEL')}
                  </button>{/if}
              </div>
            {/if}
            {#if showVehicles}<div class="span2">
                <span class="th">{t('catalog.col.vehicles')}</span>
                <VehiclePicker
                  {refdata}
                  value={fVehicles}
                  held={card.item.fitments}
                  disabled={!canEdit}
                  onchange={(v) => (fVehicles = v)}
                />
              </div>{/if}
            <label>
              <span class="th">{t('catalog.unit')}</span>
              <select class="input" bind:value={fUnit} disabled={!canEdit}>
                {#each refdata?.units ?? [] as u (u.code)}<option value={u.code}>
                    {u.name}
                  </option>{/each}
              </select>
            </label>
            {#if taxFields.enabled}
              <label>
                <span class="th">{t('tax.item.defaultCode')}</span>
                <select class="input" bind:value={fTaxCode} disabled={!canEdit}>
                  {#if fTaxCode === null}<option value={null}>—</option>{/if}
                  {#each lineTaxCodeChoices(taxFields.codes, fTaxCode) as c (c.id)}<option
                      value={c.id}
                    >
                      {c.code} · {c.name}{c.is_active ? '' : ` (${t('catalog.inactive')})`}
                    </option>{/each}
                </select>
              </label>
            {/if}
            <label>
              <span class="th">{t('catalog.bin')}</span>
              <input class="input mono" bind:value={fBin} disabled={!canEdit || !fStock} />
            </label>
            <label class="chk">
              <input type="checkbox" bind:checked={fDecimals} disabled={!canEdit} />
              <span>{t('catalog.decimals')}</span>
            </label>
            <label class="chk">
              <input type="checkbox" bind:checked={fStock} disabled={!canEdit} />
              <span>{t('catalog.isStock')}</span>
            </label>
            <label class="chk">
              <input type="checkbox" bind:checked={fActive} disabled={!canEdit} />
              <span>{t('catalog.active')}</span>
            </label>
          </div>
        {:else if activeTab === 'pricing'}
          <div class="grid">
            <label>
              <span class="th">{t('catalog.sellingPrice')}</span>
              <MoneyInput
                label={t('catalog.sellingPrice')}
                value={fSelling}
                disabled={!canPrice}
                onchange={(v) => (fSelling = v)}
              />
            </label>
            <label>
              <span class="th">{t('catalog.minPrice')}</span>
              <MoneyInput
                label={t('catalog.minPrice')}
                value={fMin}
                disabled={!canPrice}
                onchange={(v) => (fMin = v)}
              />
            </label>
            {#if canSeeCost}
              <div class="readonly">
                <span class="th">{t('catalog.lastCost')}</span>
                <span class="num mono">{formatMoney(card.item.last_cost)}</span>
              </div>
              <div class="readonly">
                <span class="th">{t('catalog.margin')}</span>
                <span class="num mono">{(card.item.margin_bp / 100).toFixed(2)}%</span>
              </div>
              <div class="readonly">
                <span class="th">{t('catalog.lastDiscount')}</span>
                <span class="num mono">
                  {(card.item.last_supplier_discount_bp / 100).toFixed(2)}%
                </span>
              </div>
            {/if}
          </div>
          {#if !canPrice}
            <p class="muted hint">{t('catalog.priceGated')}</p>
          {/if}
        {:else if activeTab === 'stock'}
          <div class="grid">
            <label>
              <span class="th">{t('catalog.reorderLevel')}</span>
              <QtyInput
                label={t('catalog.reorderLevel')}
                value={fReorder}
                allowDecimals={fDecimals}
                disabled={!canEdit}
                onchange={(v) => (fReorder = v)}
              />
            </label>
            <label>
              <span class="th">{t('catalog.reorderQty')}</span>
              <QtyInput
                label={t('catalog.reorderQty')}
                value={fReorderQty}
                allowDecimals={fDecimals}
                disabled={!canEdit}
                onchange={(v) => (fReorderQty = v)}
              />
            </label>
            <label>
              <span class="th">{t('catalog.preferredSupplier')}</span>
              <select
                class="input"
                disabled={!canEdit}
                value={fSupplier ?? ''}
                onchange={(e) =>
                  (fSupplier = e.currentTarget.value === '' ? null : Number(e.currentTarget.value))}
              >
                <option value="">—</option>
                {#each suppliers as s (s.id)}<option value={s.id}>
                    {s.code} · {s.name}
                  </option>{/each}
              </select>
            </label>
            <div class="readonly">
              <span class="th">{t('catalog.avgMonthly')}</span>
              <span class="num mono">{formatQty(card.avg_monthly_sales)}</span>
            </div>
          </div>
        {:else if activeTab === 'fitments'}
          <h3 class="th">{t('catalog.equivalents')}</h3>
          <div class="readonly-list">
            {#each vm.equivalents as eq (eq.id)}
              <div class="line mono">{eq.code} · {eq.description}</div>
            {:else}
              <p class="muted">{t('catalog.noEquivalents')}</p>
            {/each}
          </div>
        {:else if activeTab === 'barcodes'}
          <div class="readonly-list">
            {#each card.item.barcodes as b, i (i)}
              <div class="line mono">{b}</div>
            {:else}
              <p class="muted">{t('catalog.noBarcodes')}</p>
            {/each}
          </div>
          {#if canEdit}
            <button
              type="button"
              class="btn"
              disabled={vm.busy}
              onclick={() => void generateBarcode()}
            >
              {t('catalog.generateBarcode')} <kbd>Alt+G</kbd>
            </button>
          {/if}
        {/if}
      </div>

      <aside class="side">
        <div class="summary">
          <div>
            <span class="th">{t('catalog.onHand')}</span>
            <span class="big num" class:neg={card.on_hand < 0}>{formatQty(card.on_hand)}</span>
          </div>
          <div>
            <span class="th">{t('catalog.reorderLevel')}</span>
            <span class="num">{formatQty(card.item.reorder_level)}</span>
          </div>
          {#if canSeeCost && card.fifo_value !== undefined}
            <div>
              <span class="th">{t('catalog.fifoValue')}</span>
              <span class="num">{formatMoney(card.fifo_value)}</span>
            </div>
          {/if}
        </div>

        <h3 class="th">{t('catalog.recentPurchases')}</h3>
        <table class="mini">
          <thead>
            <tr>
              <th>{t('catalog.date')}</th>
              <th>{t('grnDoc.supplier')}</th>
              <th class="num">{t('grnDoc.qty')}</th>
              {#if canSeeCost}<th class="num">{t('grnDoc.cost')}</th>{/if}
            </tr>
          </thead>
          <tbody>
            {#each card.last_purchases as p, i (i)}
              <tr>
                <td class="mono">{formatDate(p.business_date)}</td>
                <td class="trunc">{p.supplier_name}</td>
                <td class="num mono">{formatQty(p.qty)}</td>
                {#if canSeeCost}<td class="num mono">{formatMoney(p.landed_unit_cost)}</td>{/if}
              </tr>
            {:else}
              <tr><td colspan={canSeeCost ? 4 : 3} class="empty">{t('catalog.none')}</td></tr>
            {/each}
          </tbody>
        </table>

        <h3 class="th">{t('catalog.recentSales')}</h3>
        <table class="mini">
          <thead>
            <tr>
              <th>{t('catalog.date')}</th>
              <th>{t('catalog.invoice')}</th>
              <th class="num">{t('grnDoc.qty')}</th>
              <th class="num">{t('catalog.price')}</th>
            </tr>
          </thead>
          <tbody>
            {#each card.last_sales as s, i (i)}
              <tr>
                <td class="mono">{formatDate(s.business_date)}</td>
                <td class="mono">{s.invoice_no}</td>
                <td class="num mono">{formatQty(s.qty)}</td>
                <td class="num mono">{formatMoney(s.unit_price)}</td>
              </tr>
            {:else}
              <tr><td colspan="4" class="empty">{t('catalog.none')}</td></tr>
            {/each}
          </tbody>
        </table>

        <h3 class="th">{t('catalog.priceHistory')}</h3>
        <table class="mini">
          <thead>
            <tr>
              <th>{t('catalog.date')}</th>
              <th>{t('catalog.field')}</th>
              <th class="num">{t('catalog.old')}</th>
              <th class="num">{t('catalog.new')}</th>
            </tr>
          </thead>
          <tbody>
            {#each card.price_history as h, i (i)}
              <tr>
                <td class="mono">{formatDate(h.changed_at.slice(0, 10))}</td>
                <td>{t(`catalog.fieldName.${h.field}`)}</td>
                <td class="num mono">{h.old_value === null ? '—' : formatMoney(h.old_value)}</td>
                <td class="num mono">{h.new_value === null ? '—' : formatMoney(h.new_value)}</td>
              </tr>
            {:else}
              <tr><td colspan="4" class="empty">{t('catalog.none')}</td></tr>
            {/each}
          </tbody>
        </table>
      </aside>
    </div>
  {:else if vm.loading}
    <p class="muted">{t('common.loading')}</p>
  {/if}
</section>

{#if quickAdd}
  <QuickAdd
    kind={quickAdd}
    onsaved={added}
    onclose={() => {
      quickAdd = null;
      void loadRefdata();
    }}
  />
{/if}

<style>
  .card {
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
  .pill.off {
    margin-left: var(--sp-2);
    padding: 0 6px;
    border-radius: 3px;
    background: var(--danger-bg);
    color: var(--danger);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
  }
  .body {
    display: grid;
    grid-template-columns: 1.3fr 1fr;
    gap: var(--sp-3);
    flex: 1;
    min-height: 0;
  }
  .form,
  .side {
    min-height: 0;
    overflow: auto;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    margin-bottom: var(--sp-3);
    border-bottom: 1px solid var(--border);
  }
  .tab {
    padding: 4px 10px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    font: inherit;
  }
  .tab.sel {
    border-bottom-color: var(--primary);
    color: var(--text);
    font-weight: 600;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .grid label,
  .readonly {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .chk {
    flex-direction: row !important;
    align-items: center;
    gap: var(--sp-2) !important;
  }
  .readonly {
    padding: 2px 0;
  }
  .readonly-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-bottom: var(--sp-3);
  }
  .line {
    padding: 2px 0;
    border-bottom: 1px solid var(--border);
  }
  .hint {
    font-size: var(--fs-small);
  }
  .summary {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    margin-bottom: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .summary > div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .big {
    font-size: calc(18px * var(--fs-scale));
    font-weight: 650;
  }
  .neg {
    color: var(--danger);
  }
  .mini {
    width: 100%;
    border-collapse: collapse;
    margin-bottom: var(--sp-2);
  }
  .mini th,
  .mini td {
    padding: 0 var(--sp-2);
    height: 24px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
    font-size: var(--fs-small);
  }
  .mini th {
    background: var(--surface-2);
  }
  .trunc {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    text-align: center;
    color: var(--text-muted);
  }
</style>
