<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type {
    FitmentInput,
    ItemSearchHit,
    RefData,
    RefListEntry,
    RefListKind,
  } from '../../lib/api/types';
  import { formatMoney, formatQty } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { vehicleFilterOptions } from '../../lib/catalog/vehicles';
  import { defaultLineTaxCode, lineTaxCodeChoices } from '../../lib/tax/partyTax';
  import { taxFields } from '../../lib/tax/taxFields.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import QuickAdd from './QuickAdd.svelte';
  import VehiclePicker from './VehiclePicker.svelte';
  import { itemListKeys } from './items.keys';
  import { ItemsState, type ItemColumn } from './items.state.svelte';

  let { tab }: ScreenProps = $props();
  const list = new ItemsState(untrack(() => tab.state));
  let searchEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();
  let refdata = $state.raw<RefData | null>(null);
  const canEdit = $derived(session.can(['items.edit']));
  const canSeeCost = $derived(session.can('items.view_cost'));

  let createOpen = $state(false);
  let createError = $state('');
  let createBusy = $state(false);
  let newCode = $state('');
  let newDescription = $state('');
  let newCategory = $state<number | null>(null);
  let newMake = $state<number | null>(null);
  let newRequestId = '';
  let newVehicles = $state.raw<FitmentInput[]>([]);
  let quickAdd = $state<RefListKind | null>(null);
  let newUnit = $state('');
  let newStock = $state(true);
  let newPrice = $state(0);
  let newReorder = $state(0);
  let newTaxCode = $state<number | null>(null);

  const COLUMN_ORDER: ItemColumn[] = ['make', 'vehicles', 'bin', 'on_hand', 'price', 'cost'];

  onMount(() => {
    void list.run();
    void taxFields.load();
    void loadRefdata();
    queueMicrotask(() => searchEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      itemListKeys({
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
        refresh: () => void list.run(),
        print: () => toasts.show(t('catalog.printLater'), 'info'),
        filters: () => searchEl?.focus(),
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
    if (entry.kind === 'MAKE') newMake = entry.id;
    if (entry.kind === 'CATEGORY') newCategory = entry.id;
    if (entry.kind === 'VEHICLE_MODEL' && entry.brand_id !== null)
      newVehicles = [
        ...newVehicles.filter((f) => !f.is_universal),
        { brand_id: entry.brand_id, model_id: entry.id, is_universal: false },
      ];
  }

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${list.cursor}"]`)?.focus();
  }

  async function open(item: ItemSearchHit | undefined): Promise<void> {
    if (!item) return;
    await openScreen('items.card', { id: item.id }, `${item.code} · ${item.description}`);
  }

  function startCreate(): void {
    if (!canEdit) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    newCode = '';
    newDescription = '';
    newCategory = null;
    newMake = null;
    newVehicles = [];
    // The lists may have changed since this screen opened (F03-FR-009).
    void loadRefdata();
    newRequestId = crypto.randomUUID();
    // The first unit the backend lists (PCS in the seed). A hard-coded code is not always a real unit.
    newUnit = refdata?.units[0]?.code ?? '';
    newStock = true;
    newPrice = 0;
    newReorder = 0;
    newTaxCode = defaultLineTaxCode(taxFields.codes);
    createError = '';
    createOpen = true;
  }

  async function create(): Promise<void> {
    if (createBusy) return;
    if (newCode.trim() === '' || newDescription.trim() === '') {
      createError = t('catalog.createRequired');
      return;
    }
    if (newCategory === null) {
      createError = t('catalog.categoryRequired');
      return;
    }
    createBusy = true;
    createError = '';
    try {
      const item = await api.items.create({
        code: newCode.trim(),
        description: newDescription.trim(),
        client_request_id: newRequestId,
        category_id: newCategory,
        make_id: newMake,
        fitments: newVehicles,
        unit: newUnit,
        is_stock: newStock,
        selling_price: newPrice,
        reorder_level: newReorder,
        tax_code_id: newTaxCode ?? undefined,
      });
      createOpen = false;
      toasts.show(t('catalog.created', { code: item.code }), 'success');
      await list.run();
      await openScreen('items.card', { id: item.id }, `${item.code} · ${item.description}`);
    } catch (e) {
      createError = isApiError(e) ? e.message : t('catalog.createFailed');
    } finally {
      createBusy = false;
    }
  }
</script>

<section class="list">
  <header>
    <div>
      <h1>{t('catalog.title')}</h1>
      <p class="muted">{t('catalog.subtitle')}</p>
    </div>
    <div class="actions">
      {#if canEdit}
        <button class="btn" onclick={startCreate}>{t('catalog.new')} <kbd>Ins</kbd></button>
      {/if}
      <details class="cols">
        <summary class="btn">{t('catalog.columns')}</summary>
        <div class="colmenu">
          {#each COLUMN_ORDER as column (column)}
            {#if column !== 'cost' || canSeeCost}
              <label class="chk">
                <input
                  type="checkbox"
                  checked={list.columns[column]}
                  onchange={() => list.toggleColumn(column)}
                />
                <span>{t(`catalog.col.${column}`)}</span>
              </label>
            {/if}
          {/each}
        </div>
      </details>
      <button class="btn" onclick={() => void list.run()}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
    </div>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('catalog.search')}</span>
      <input
        bind:this={searchEl}
        class="input"
        placeholder={t('catalog.searchPlaceholder')}
        bind:value={list.query}
        oninput={() => void list.run()}
      />
    </label>
    <label>
      <span class="th">{t('catalog.category')}</span>
      <select class="input" bind:value={list.category} onchange={() => void list.run()}>
        <option value="">{t('catalog.all')}</option>
        {#each refdata?.categories ?? [] as c (c.id)}<option value={String(c.id)}>
            {c.name}
          </option>{/each}
      </select>
    </label>
    <label>
      <span class="th">{t('catalog.make')}</span>
      <select class="input" bind:value={list.make} onchange={() => void list.run()}>
        <option value="">{t('catalog.all')}</option>
        {#each refdata?.makes ?? [] as m (m.id)}<option value={String(m.id)}>
            {m.name}
          </option>{/each}
      </select>
    </label>
    <label>
      <span class="th">{t('catalog.vehicle')}</span>
      <select class="input" bind:value={list.vehicle} onchange={() => void list.run()}>
        <option value="">{t('catalog.all')}</option>
        {#each vehicleFilterOptions(refdata, t('catalog.allModels')) as v (v.value)}
          <option value={v.value}>{v.label}</option>
        {/each}
      </select>
    </label>
    <label class="chk">
      <input type="checkbox" bind:checked={list.inStock} onchange={() => void list.run()} />
      {t('catalog.inStock')}
    </label>
  </div>

  <ErrorPanel message={list.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('catalog.col.code')}</th>
          <th>{t('catalog.col.description')}</th>
          {#if list.columns.make}<th>{t('catalog.col.make')}</th>{/if}
          {#if list.columns.vehicles}<th>{t('catalog.col.vehicles')}</th>{/if}
          {#if list.columns.bin}<th>{t('catalog.col.bin')}</th>{/if}
          {#if list.columns.on_hand}<th class="num">{t('catalog.col.on_hand')}</th>{/if}
          {#if list.columns.price}<th class="num">{t('catalog.col.price')}</th>{/if}
          {#if list.columns.cost && canSeeCost}<th class="num">{t('catalog.col.cost')}</th>{/if}
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each list.rows as item, i (item.id)}
          <tr
            data-row={i}
            tabindex={i === list.cursor ? 0 : -1}
            class:cur={i === list.cursor}
            onfocus={() => (list.cursor = i)}
            onclick={() => void open(item)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void open(item);
              }
            }}
          >
            <td class="mono">{item.code}</td>
            <td>{item.description}</td>
            {#if list.columns.make}<td>{item.make}</td>{/if}
            {#if list.columns.vehicles}<td class="muted">{item.vehicles}</td>{/if}
            {#if list.columns.bin}<td class="mono">{item.bin_location || '—'}</td>{/if}
            {#if list.columns.on_hand}
              <td class="num mono" class:neg={item.on_hand < 0}>{formatQty(item.on_hand)}</td>
            {/if}
            {#if list.columns.price}
              <td class="num mono">{formatMoney(item.selling_price)}</td>
            {/if}
            {#if list.columns.cost && canSeeCost}
              <td class="num mono">
                {item.last_cost !== undefined ? formatMoney(item.last_cost) : '—'}
              </td>
            {/if}
          </tr>
        {:else}
          <tr>
            <td colspan={8} class="empty">
              {list.loading ? t('common.loading') : t('catalog.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('catalog.open')} · <kbd>Ins</kbd>
    {t('catalog.new')} ·
    <kbd>F5</kbd>
    {t('legend.refresh')} · <kbd>Alt+F</kbd>
    {t('legend.filters')}
  </p>
</section>

{#if createOpen}
  <Modal
    label={t('catalog.newTitle')}
    width={620}
    onbackdrop={() => (createOpen = false)}
    bindings={[
      { keys: 'escape', handler: () => (createOpen = false), legend: 'legend.cancel' },
      { keys: 'f5', handler: () => void create(), legend: 'legend.save' },
    ]}
  >
    <div class="dialog">
      <h2>{t('catalog.newTitle')}</h2>
      <div class="grid">
        <label>
          <span class="th">{t('catalog.col.code')}</span>
          <input class="input mono" data-autofocus bind:value={newCode} />
        </label>
        <label class="span2">
          <span class="th">{t('catalog.col.description')}</span>
          <input class="input" bind:value={newDescription} />
        </label>
        <label>
          <span class="th">{t('catalog.category')}</span>
          <select class="input" bind:value={newCategory}>
            <option value={null}>—</option>
            {#each refdata?.categories ?? [] as c (c.id)}<option value={c.id}>
                {c.name}
              </option>{/each}
          </select>
        </label>
        <label>
          <span class="th">{t('catalog.make')}</span>
          <select class="input" bind:value={newMake}>
            <option value={null}>—</option>
            {#each refdata?.makes ?? [] as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
          </select>
        </label>
        <div class="span2 quick">
          <button type="button" class="btn" onclick={() => (quickAdd = 'CATEGORY')}>
            {t('reflist.add.CATEGORY')}
          </button>
          <button type="button" class="btn" onclick={() => (quickAdd = 'MAKE')}>
            {t('reflist.add.MAKE')}
          </button>
          <button type="button" class="btn" onclick={() => (quickAdd = 'VEHICLE_MODEL')}>
            {t('reflist.add.VEHICLE_MODEL')}
          </button>
        </div>
        <div class="span2">
          <span class="th">{t('catalog.col.vehicles')}</span>
          <VehiclePicker {refdata} value={newVehicles} onchange={(v) => (newVehicles = v)} />
        </div>
        <label>
          <span class="th">{t('catalog.unit')}</span>
          <select class="input" bind:value={newUnit}>
            {#each refdata?.units ?? [] as u (u.code)}<option value={u.code}>
                {u.name}
              </option>{/each}
          </select>
        </label>
        <label class="chk">
          <input type="checkbox" bind:checked={newStock} />
          <span>{t('catalog.isStock')}</span>
        </label>
        {#if taxFields.enabled}
          <label>
            <span class="th">{t('tax.item.defaultCode')}</span>
            <select class="input" bind:value={newTaxCode}>
              {#each lineTaxCodeChoices(taxFields.codes, newTaxCode) as c (c.id)}<option
                  value={c.id}
                >
                  {c.code} · {c.name}
                </option>{/each}
            </select>
          </label>
        {/if}
        <label>
          <span class="th">{t('catalog.col.price')}</span>
          <MoneyInput
            label={t('catalog.col.price')}
            value={newPrice}
            onchange={(v) => (newPrice = v)}
          />
        </label>
        <label>
          <span class="th">{t('catalog.reorderLevel')}</span>
          <input class="input num" type="number" min="0" bind:value={newReorder} />
        </label>
      </div>
      <p class="error" role="alert">{createError}</p>
      <div class="actions">
        <button class="btn" onclick={() => (createOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" disabled={createBusy} onclick={() => void create()}>
          {createBusy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
        </button>
      </div>
    </div>
  </Modal>
{/if}
{#if createOpen && quickAdd}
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
    font-size: 22px;
  }
  .actions {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
  }
  .cols {
    position: relative;
  }
  .cols summary {
    list-style: none;
  }
  .cols summary::-webkit-details-marker {
    display: none;
  }
  .colmenu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 160px;
    padding: var(--sp-2);
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: var(--shadow-pop);
  }
  .chk {
    display: flex;
    align-items: center;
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
  .filters select {
    min-width: 130px;
  }
  .filters label.chk {
    flex-direction: row;
    align-items: center;
    height: var(--input-h);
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
    gap: var(--sp-3);
    padding: var(--sp-5);
    overflow: auto;
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .dialog h2 {
    font-size: 17px;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .grid label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
</style>
