<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import Barcode from '../../lib/components/Barcode.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import LookupField, { type LookupOption } from '../../lib/components/LookupField.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import LabelDecodeDialog from './LabelDecodeDialog.svelte';
  import LabelTemplateDialog from './LabelTemplateDialog.svelte';
  import { labelKeys } from './labels.keys';
  import { LabelsState, type LabelSourceKind } from './labels.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new LabelsState(untrack(() => tab.state));

  /** Decoding is for the Owner and a Manager (F14-FR-008); the server checks it again. */
  const canDecode = $derived(session.roleCode === 'OWNER' || session.roleCode === 'MANAGER');
  const canEditTemplates = $derived(session.can('settings.edit'));

  let decodeOpen = $state(false);
  let templatesOpen = $state(false);

  /** The company name for the prototype's own label drawing; the backend render has its own. */
  let shopName = $state('');

  async function loadShopName(): Promise<void> {
    try {
      shopName = (await api.admin.company()).business_name;
    } catch {
      shopName = '';
    }
  }

  onMount(() => {
    void vm.init();
    void loadShopName();
  });

  $effect(() =>
    keys.mount(
      'screen',
      labelKeys({
        refresh: () => void vm.refresh(),
        print: () => void print(),
        decode: () => {
          if (canDecode) decodeOpen = true;
        },
        templates: () => {
          if (canEditTemplates) templatesOpen = true;
        },
      }),
    ),
  );

  async function print(): Promise<void> {
    if (!inputsReady()) return;
    const result = await vm.print();
    if (result) {
      toasts.show(
        t('labels.printed', { count: result.printed_labels, job: result.job_id }),
        'success',
      );
    }
  }

  /** The item lookup: the same search as the GRN and invoice screens. */
  async function searchItems(query: string): Promise<LookupOption[]> {
    const hits = await api.items.search({ query, limit: 20 });
    return hits.map((h) => ({
      id: h.id,
      code: h.code,
      description: h.description,
      meta: h.make,
      price: h.selling_price,
    }));
  }

  const kinds: LabelSourceKind[] = ['GRN', 'STOCK_COUNT', 'PRICE_CHANGE', 'ITEM'];
  const kindLabel = (k: LabelSourceKind): string =>
    k === 'GRN'
      ? t('labels.src.grn')
      : k === 'STOCK_COUNT'
        ? t('labels.src.count')
        : k === 'PRICE_CHANGE'
          ? t('labels.src.prices')
          : t('labels.src.item');

  const template = $derived(
    vm.templates.find((tpl) => tpl.id === vm.templateId) ?? vm.preview?.template ?? null,
  );

  /** The label count is the sum of the line quantities (one line can hold many labels). */
  const labelCount = $derived(vm.preview?.labels.reduce((n, label) => n + label.qty, 0) ?? 0);

  /** An SVG sheet is shown as an image: a data URL runs no script. */
  function svgSrc(content: string): string {
    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(content)}`;
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('labels.title')}</h1>
      <p class="muted">{t('labels.subtitle')}</p>
    </div>
    <div class="tools">
      {#if canEditTemplates}
        <button class="btn" onclick={() => (templatesOpen = true)}>
          {t('labels.templates')} <kbd>F7</kbd>
        </button>
      {/if}
      {#if canDecode}
        <button class="btn" onclick={() => (decodeOpen = true)}>
          {t('labels.decode')} <kbd>F6</kbd>
        </button>
      {/if}
      <button class="btn" onclick={() => void vm.refresh()}>
        {t('common.refresh')} <kbd>F5</kbd>
      </button>
      <button
        class="btn btn-primary"
        disabled={!vm.preview || vm.printing}
        onclick={() => void print()}
      >
        {vm.printing ? t('common.wait') : t('labels.print')} <kbd>F8</kbd>
      </button>
    </div>
  </header>

  <div class="filters">
    <label>
      <span class="th">{t('labels.source')}</span>
      <select
        class="input"
        aria-label={t('labels.source')}
        value={vm.sourceKind}
        onchange={(e) =>
          void vm.setSourceKind((e.currentTarget as HTMLSelectElement).value as LabelSourceKind)}
      >
        {#each kinds as k (k)}
          <option value={k}>{kindLabel(k)}</option>
        {/each}
      </select>
    </label>

    {#if vm.sourceKind === 'GRN'}
      <label class="grow">
        <span class="th">{t('labels.grn')}</span>
        <select
          class="input"
          aria-label={t('labels.grn')}
          value={vm.grnId ?? ''}
          onchange={(e) => void vm.selectGrn(Number((e.currentTarget as HTMLSelectElement).value))}
        >
          {#each vm.grns as grn (grn.id)}
            <option value={grn.id}>{grn.number} · {grn.supplier_name}</option>
          {/each}
        </select>
      </label>
    {:else if vm.sourceKind === 'STOCK_COUNT'}
      <label class="grow">
        <span class="th">{t('labels.countSource')}</span>
        <select
          class="input"
          aria-label={t('labels.countSource')}
          value={vm.countId ?? ''}
          onchange={(e) =>
            void vm.selectCount(Number((e.currentTarget as HTMLSelectElement).value))}
        >
          {#each vm.counts as count (count.id)}
            <option value={count.id}>{count.number} · {count.business_date}</option>
          {/each}
        </select>
      </label>
    {:else if vm.sourceKind === 'PRICE_CHANGE'}
      <div class="period">
        <DateInput
          label={t('labels.from')}
          value={vm.periodFrom}
          businessDate={vm.periodTo}
          onchange={(v) => void vm.setPeriod(v, vm.periodTo)}
        />
        <DateInput
          label={t('labels.to')}
          value={vm.periodTo}
          businessDate={vm.periodTo}
          onchange={(v) => void vm.setPeriod(vm.periodFrom, v)}
        />
      </div>
    {:else}
      <div class="grow item">
        <LookupField
          label={t('labels.item')}
          placeholder={vm.itemLabel || t('labels.itemPlaceholder')}
          search={searchItems}
          onpick={(o) => void vm.pickItem(o.id, o.code)}
        />
      </div>
      <label class="narrow">
        <span class="th">{t('labels.qty')}</span>
        <input
          class="input mono"
          type="number"
          min="1"
          aria-label={t('labels.qty')}
          value={vm.itemQty}
          onchange={(e) => void vm.setItemQty(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </label>
    {/if}

    <label>
      <span class="th">{t('labels.template')}</span>
      <select
        class="input"
        aria-label={t('labels.template')}
        value={vm.templateId ?? ''}
        onchange={(e) =>
          void vm.selectTemplate(Number((e.currentTarget as HTMLSelectElement).value))}
      >
        {#each vm.templates as tpl (tpl.id)}
          <option value={tpl.id}>{tpl.name}</option>
        {/each}
      </select>
    </label>
    <label class="narrow">
      <span class="th">{t('labels.start')}</span>
      <input
        class="input mono"
        type="number"
        min="0"
        aria-label={t('labels.start')}
        value={vm.startPosition}
        onchange={(e) => void vm.setStart(Number((e.currentTarget as HTMLInputElement).value))}
      />
    </label>
  </div>

  <ErrorPanel message={vm.error} />

  {#if vm.preview && template}
    <div class="summary">
      <span class="th">{t('labels.sheet')}</span>
      <span class="muted">
        {vm.preview.source_label} · {template.name} ·
        {t('labels.count', { count: labelCount })}
        {#if vm.startPosition > 0}
          · {t('labels.offset', { position: vm.startPosition })}
        {/if}
      </span>
    </div>

    {#if vm.preview.render}
      <!-- The sheet as the printer gets it (the backend render): the text, or the SVG page. -->
      <div class="sheet render" data-format={vm.preview.render.format}>
        {#if vm.preview.render.format === 'SVG'}
          <img class="svg" alt={t('labels.render')} src={svgSrc(vm.preview.render.content)} />
        {:else}
          <pre class="mono text">{vm.preview.render.content}</pre>
        {/if}
      </div>
    {:else}
      <div
        class="sheet"
        class:thermal={template.kind === 'THERMAL'}
        class:dot={template.kind === 'DOT_MATRIX'}
      >
        {#each Array.from({ length: vm.preview.start_position }) as _, i (i)}
          <div class="label blank" aria-hidden="true"></div>
        {/each}
        {#each vm.preview.labels as label (label.item_id + '-' + label.qty)}
          <div class="label">
            {#if template.kind === 'DOT_MATRIX'}
              <div class="mono code">{label.code}</div>
              <div class="mono price">
                {label.price_code ?? ''}{#if label.cost_code}<span class="slash">
                    /
                  </span>{label.cost_code}{/if}
              </div>
              <div class="desc">{label.description}</div>
              <div class="shop">{shopName || t('labels.shop')}</div>
            {:else}
              <div class="mono code">{label.code}</div>
              <div class="desc">{label.description}</div>
              <div class="mono price">{formatMoney(label.price)}</div>
              {#if label.barcode}
                <Barcode value={label.barcode} label={label.code} />
              {/if}
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    <p class="muted empty">{vm.loading ? t('common.loading') : t('labels.empty')}</p>
  {/if}

  <p class="muted hint">
    <kbd>F5</kbd>
    {t('legend.refresh')} · <kbd>F8</kbd>
    {t('legend.printLabels')}
    {#if canDecode}· <kbd>F6</kbd> {t('labels.decodeKey')}{/if}
    {#if canEditTemplates}· <kbd>F7</kbd> {t('labels.templatesKey')}{/if}
  </p>
</section>

{#if decodeOpen}
  <LabelDecodeDialog onclose={() => (decodeOpen = false)} />
{/if}

{#if templatesOpen}
  <LabelTemplateDialog
    templates={vm.templates}
    initialId={vm.templateId}
    onsaved={() => void vm.reloadTemplates()}
    onclose={() => (templatesOpen = false)}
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
    font-size: 22px;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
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
    flex: 1 1 180px;
    flex-direction: column;
    gap: 2px;
  }
  .filters label.grow {
    flex: 2 1 260px;
  }
  .filters label.narrow {
    flex: 0 0 100px;
  }
  .period {
    display: flex;
    flex: 2 1 320px;
    gap: var(--sp-2);
  }
  .item {
    flex: 2 1 260px;
  }
  .summary {
    display: flex;
    gap: var(--sp-2);
    align-items: baseline;
    font-size: var(--fs-small);
  }
  .sheet {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    align-content: start;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: #fbfaf5;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: #101418;
  }
  .sheet.dot {
    grid-template-columns: repeat(5, minmax(0, 1fr));
  }
  .sheet.thermal {
    grid-template-columns: minmax(0, 320px);
    justify-content: center;
  }
  .sheet.render {
    display: block;
  }
  .sheet.render .text {
    margin: 0;
    font-size: 12px;
    line-height: 1.35;
    white-space: pre;
    overflow: auto;
  }
  .sheet.render .svg {
    display: block;
    max-width: 100%;
    height: auto;
  }
  .label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    min-height: 72px;
    border: 1px dashed #c9c4b4;
    border-radius: 3px;
    background: #fffef9;
    overflow: hidden;
  }
  .label.blank {
    background: transparent;
    border-style: dotted;
  }
  .dot .label {
    min-height: 64px;
  }
  .code {
    font-size: 10.5px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .price {
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.08em;
  }
  .slash {
    opacity: 0.6;
    margin: 0 2px;
  }
  .desc {
    font-size: 10px;
    color: #4a5562;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .shop {
    font-size: 9px;
    color: #6a7480;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .empty {
    padding: var(--sp-6);
    text-align: center;
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
