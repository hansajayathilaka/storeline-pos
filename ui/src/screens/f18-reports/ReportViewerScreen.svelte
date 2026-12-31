<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type {
    PrintKind,
    PrintPreviewResult,
    ReportCell,
    ReportColumn,
    ReportRow,
  } from '../../lib/api/types';
  import { formatDate, formatMoney, formatPct, formatQty, formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { openScreen } from '../../lib/shell/navigation';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { findReport } from '../../lib/reports/catalogue';
  import { filterFields, type FilterKey, type FilterField } from '../../lib/reports/filters';
  import { reportViewerKeys } from './viewer.keys';
  import { PAGE_SIZES, ReportViewerState } from './viewer.state.svelte';

  let { tab }: ScreenProps = $props();
  const params = untrack(() => tab.params);
  const reportId = String(params.id ?? '');
  const def = findReport(reportId);
  const businessDate = session.businessDate;
  const vm = new ReportViewerState(
    untrack(() => tab.state),
    reportId,
    businessDate,
  );

  let tableEl: HTMLElement | undefined = $state();
  let filtersEl: HTMLElement | undefined = $state();
  let presetOpen = $state(false);
  let presetName = $state('');
  let presetError = $state('');

  onMount(() => {
    void vm.run();
    void vm.loadPresets();
  });

  $effect(() =>
    keys.mount(
      'screen',
      reportViewerKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor((vm.result?.rows.length ?? 1) - 1);
          void focusRow();
        },
        open: () => openRow(vm.result?.rows[vm.cursor]),
        prevPage: () => vm.setPage(vm.page - 1),
        nextPage: () => vm.setPage(vm.page + 1),
        run: () => void vm.run(),
        print: () => void vm.print(),
        exportCsv: () => void doExport('CSV'),
        focusFilters: () => filtersEl?.querySelector<HTMLElement>('input, select, button')?.focus(),
      }),
    ),
  );

  const fields = $derived(
    filterFields(reportId).filter(
      (f) => f.kind !== 'select' || f.key !== 'vehicle_model_id' || moduleOn('vehicles'),
    ),
  );
  /** Columns of a module that is off are left out; a mechanic already on a document still shows. */
  const columns = $derived(
    (vm.result?.columns ?? []).filter((c) => {
      if (c.key === 'vehicles') return moduleOn('vehicles');
      if (c.key === 'mechanic')
        return moduleOn('mechanics') || (vm.result?.rows ?? []).some((r) => r.cells.mechanic);
      return true;
    }),
  );
  const rows = $derived(vm.result?.rows ?? []);

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function openRow(row: ReportRow | undefined): void {
    if (!row?.drill) return;
    void openScreen(row.drill.screen, row.drill.params);
  }

  function align(col: ReportColumn): boolean {
    return ['money', 'qty', 'int', 'pct'].includes(col.type);
  }

  function text(col: ReportColumn, value: ReportCell): string {
    if (value === null || value === undefined) return '';
    switch (col.type) {
      case 'money':
        return formatMoney(Number(value));
      case 'qty':
        return formatQty(Number(value));
      case 'pct':
        return formatPct(Number(value));
      case 'date':
        return formatDate(String(value));
      case 'status':
        return t(`report.status.${String(value)}`);
      case 'label':
        return t(String(value));
      default:
        return String(value);
    }
  }

  /** The bytes of a base64 file body (the XLSX export). */
  function base64Bytes(text: string): ArrayBuffer {
    const bin = atob(text);
    const out = new Uint8Array(new ArrayBuffer(bin.length));
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out.buffer;
  }

  async function doExport(format: 'CSV' | 'XLSX'): Promise<void> {
    const result = await vm.exportReport(format);
    if (!result) return;
    const blob =
      result.encoding === 'BASE64'
        ? new Blob([base64Bytes(result.content)], { type: result.mime })
        : new Blob([result.content], { type: result.mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = result.filename;
    a.click();
    URL.revokeObjectURL(url);
    toasts.show(t('report.filter.exported', { name: result.filename }), 'success');
  }

  async function doPrint(kind: PrintKind): Promise<PrintPreviewResult> {
    const preview = await vm.print(kind);
    if (!preview) throw new Error('print failed');
    return preview;
  }

  async function doPreview(kind: PrintKind): Promise<PrintPreviewResult> {
    return doPrint(kind);
  }

  function openPreset(): void {
    presetName = '';
    presetError = '';
    presetOpen = true;
  }

  async function savePreset(): Promise<void> {
    if (presetName.trim() === '') {
      presetError = t('report.filter.presetRequired');
      return;
    }
    const ok = await vm.savePreset(presetName.trim());
    if (!ok) {
      presetError = vm.error;
      return;
    }
    presetOpen = false;
    toasts.show(t('report.filter.presetSaved'), 'success');
  }

  type SelectField = Extract<FilterField, { kind: 'select' }>;

  /** The value a select shows: the filter's value, or `''` for all. */
  function selectValue(key: FilterKey): string {
    const value = vm.filters[key];
    return value === undefined || value === null ? '' : String(value);
  }

  /** A select's choice as the filter value: `''` clears the filter, ids are numbers. */
  function setSelect(field: SelectField, value: string): void {
    if (value === '') vm.setFilter(field.key, undefined);
    else vm.setFilter(field.key, field.valueType === 'id' ? Number(value) : value);
    void vm.run();
  }

  /** A whole number: blank clears it; otherwise the value is kept at or above the field's minimum. */
  function setNumber(field: Extract<FilterField, { kind: 'number' }>, value: string): void {
    const n = Math.trunc(Number(value));
    vm.setFilter(
      field.key,
      value.trim() === '' || !Number.isFinite(n) ? undefined : Math.max(field.min, n),
    );
  }

  /** A yes/no switch: on sets the filter, off clears it. */
  function setToggle(key: FilterKey, on: boolean): void {
    vm.setFilter(key, on ? true : undefined);
    void vm.run();
  }

  /** A fixed choice: the value is kept as chosen (`''` clears it). */
  function setChoice(key: FilterKey, value: string): void {
    vm.setFilter(key, value === '' ? undefined : value);
    void vm.run();
  }
</script>

<section class="viewer">
  {#if def}
    <header>
      <div>
        <h1>{t(def.titleKey)}</h1>
        {#if vm.result}
          <p class="muted small">
            {t('report.generated', {
              time: formatTimestamp(vm.result.generated_at),
              user: session.user?.full_name ?? '',
            })}
            · {t('report.rows', { count: vm.result.total_rows })}
          </p>
        {/if}
      </div>
      <div class="actions">
        <button class="btn" disabled={vm.loading} onclick={() => void vm.run()}>
          {t('report.filter.run')} <kbd>F5</kbd>
        </button>
        <button class="btn" onclick={() => void doPrint('DOT_MATRIX')}>
          {t('report.print')} <kbd>F8</kbd>
        </button>
        {#if vm.result?.can_export}
          <button class="btn" disabled={vm.exporting} onclick={() => void doExport('CSV')}>
            {t('report.filter.exportCsv')} <kbd>Alt+E</kbd>
          </button>
          <button class="btn" disabled={vm.exporting} onclick={() => void doExport('XLSX')}>
            {t('report.filter.exportXlsx')}
          </button>
        {/if}
      </div>
    </header>

    <div class="filters" bind:this={filtersEl}>
      {#each fields as field, i (i)}
        {#if field.kind === 'date'}
          <label>
            <span class="th">{t(field.labelKey)}</span>
            <DateInput
              label={t(field.labelKey)}
              value={vm.filters[field.key] ?? businessDate}
              {businessDate}
              onchange={(v) => {
                vm.setFilter(field.key, v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
        {:else if field.kind === 'period'}
          <label>
            <span class="th">{t('report.filter.from')}</span>
            <DateInput
              label={t('report.filter.from')}
              value={vm.filters.from ?? businessDate}
              {businessDate}
              onchange={(v) => {
                vm.setFilter('from', v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
          <label>
            <span class="th">{t('report.filter.to')}</span>
            <DateInput
              label={t('report.filter.to')}
              value={vm.filters.to ?? businessDate}
              {businessDate}
              onchange={(v) => {
                vm.setFilter('to', v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
        {:else if field.kind === 'select'}
          <label>
            <span class="th">{t(field.labelKey)}</span>
            <select
              class="input"
              aria-label={t(field.labelKey)}
              value={selectValue(field.key)}
              onchange={(e) => setSelect(field, e.currentTarget.value)}
            >
              <option value="">{t(field.allLabelKey)}</option>
              {#each vm.result?.options[field.optionsKey] ?? [] as option (option.value)}
                <option value={String(option.value)}>{option.label}</option>
              {/each}
            </select>
          </label>
        {:else if field.kind === 'choice'}
          <label>
            <span class="th">{t(field.labelKey)}</span>
            <select
              class="input"
              aria-label={t(field.labelKey)}
              value={selectValue(field.key)}
              onchange={(e) => setChoice(field.key, e.currentTarget.value)}
            >
              {#each field.choices as choice (choice.value)}
                <option value={choice.value}>{t(choice.labelKey)}</option>
              {/each}
            </select>
          </label>
        {:else if field.kind === 'number'}
          <label>
            <span class="th">{t(field.labelKey)}</span>
            <input
              class="input num"
              type="number"
              inputmode="numeric"
              min={field.min}
              step="1"
              aria-label={t(field.labelKey)}
              placeholder={String(field.fallback)}
              value={vm.filters[field.key] ?? ''}
              oninput={(e) => setNumber(field, e.currentTarget.value)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void vm.run();
                }
              }}
            />
          </label>
        {:else if field.kind === 'compare'}
          <label>
            <span class="th">{t('report.filter.compareFrom')}</span>
            <DateInput
              label={t('report.filter.compareFrom')}
              value={vm.filters.compare_from ?? businessDate}
              {businessDate}
              onchange={(v) => {
                vm.setFilter('compare_from', v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
          <label>
            <span class="th">{t('report.filter.compareTo')}</span>
            <DateInput
              label={t('report.filter.compareTo')}
              value={vm.filters.compare_to ?? businessDate}
              {businessDate}
              onchange={(v) => {
                vm.setFilter('compare_to', v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
        {:else if field.kind === 'money'}
          <label>
            <span class="th">{t(field.labelKey)}</span>
            <MoneyInput
              label={t(field.labelKey)}
              value={vm.filters[field.key] ?? null}
              allowNegative
              onchange={(v) => {
                vm.setFilter(field.key, v);
                void vm.run();
              }}
              onenter={() => void vm.run()}
            />
          </label>
        {:else if field.kind === 'toggle'}
          <label class="check">
            <input
              type="checkbox"
              checked={vm.filters[field.key] === true}
              onchange={(e) => setToggle(field.key, e.currentTarget.checked)}
            />
            <span>{t(field.labelKey)}</span>
          </label>
        {:else if field.kind === 'text'}
          <label class="grow">
            <span class="th">{t(field.labelKey)}</span>
            <input
              class="input"
              placeholder={t(field.placeholderKey)}
              value={selectValue(field.key)}
              oninput={(e) => vm.setFilter(field.key, e.currentTarget.value)}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void vm.run();
                }
              }}
            />
          </label>
        {/if}
      {/each}

      <label>
        <span class="th">{t('report.filter.preset')}</span>
        <select
          class="input"
          aria-label={t('report.filter.preset')}
          value=""
          onchange={(e) => {
            const id = Number(e.currentTarget.value);
            if (id) vm.applyPreset(id);
            e.currentTarget.value = '';
          }}
        >
          <option value="">{t('report.filter.noPreset')}</option>
          {#each vm.presets as preset (preset.id)}
            <option value={String(preset.id)}>{preset.name}</option>
          {/each}
        </select>
      </label>
      <button class="btn" onclick={openPreset}>{t('report.filter.savePreset')}</button>
    </div>

    <ErrorPanel message={vm.error} />

    {#if vm.result}
      <div class="summary">
        {#each vm.result.filters as f (f.label_key)}
          <span><span class="th">{t(f.label_key)}</span> {f.value}</span>
        {/each}
      </div>

      <div class="tablewrap">
        <table>
          <thead>
            <tr>
              {#each columns as col (col.key)}
                <th class:num={align(col)}>
                  {col.label_key === '' ? col.label : t(col.label_key)}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody bind:this={tableEl}>
            {#each rows as row, i (row.key)}
              <tr
                data-row={i}
                tabindex={i === vm.cursor ? 0 : -1}
                class:cur={i === vm.cursor}
                class:linked={row.drill !== undefined}
                onfocus={() => (vm.cursor = i)}
                onclick={() => openRow(row)}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    openRow(row);
                  }
                }}
              >
                {#each columns as col (col.key)}
                  <td
                    class:num={align(col)}
                    class:mono={col.type === 'mono' || col.type === 'date'}
                  >
                    {text(col, row.cells[col.key] ?? null)}
                  </td>
                {/each}
              </tr>
            {:else}
              <tr>
                <td colspan={Math.max(1, columns.length)} class="empty">
                  {vm.loading ? t('common.loading') : t('report.empty')}
                </td>
              </tr>
            {/each}
          </tbody>
          {#if rows.length > 0 && Object.keys(vm.result.totals).length > 0}
            <tfoot>
              <tr>
                {#each columns as col, i (col.key)}
                  <td class:num={align(col)}>
                    {i === 0 ? t('report.col.total') : text(col, vm.result.totals[col.key] ?? null)}
                  </td>
                {/each}
              </tr>
            </tfoot>
          {/if}
        </table>
      </div>
      {#if vm.result.total_rows > 0}
        <nav class="pager" aria-label={t('report.pager')}>
          <button
            class="btn"
            disabled={vm.loading || vm.page <= 1}
            onclick={() => vm.setPage(vm.page - 1)}
          >
            ‹ {t('report.prevPage')} <kbd>PgUp</kbd>
          </button>
          <span class="muted">
            {t('report.pageOf', {
              page: vm.page,
              pages: vm.pageCount,
              total: vm.result.total_rows,
            })}
          </span>
          <button
            class="btn"
            disabled={vm.loading || vm.page >= vm.pageCount}
            onclick={() => vm.setPage(vm.page + 1)}
          >
            {t('report.nextPage')} › <kbd>PgDn</kbd>
          </button>
          <label class="pager-size">
            {t('report.pageSize')}
            <select
              value={vm.pageSize}
              disabled={vm.loading}
              onchange={(e) => vm.setPageSize(Number((e.currentTarget as HTMLSelectElement).value))}
            >
              {#each PAGE_SIZES as size (size)}
                <option value={size}>{size}</option>
              {/each}
            </select>
          </label>
        </nav>
      {/if}
    {:else if vm.loading}
      <p class="muted loading">{t('common.loading')}</p>
    {/if}

    <p class="muted hint">
      <kbd>↑↓</kbd> · <kbd>Enter</kbd>
      {t('legend.open')} · <kbd>F5</kbd>
      {t('legend.runReport')}
      · <kbd>F8</kbd>
      {t('legend.print')} · <kbd>Alt+F</kbd>
      {t('legend.filters')}
    </p>
  {:else}
    <p class="muted loading">{t('rep.notAvailable')}</p>
  {/if}
</section>

{#if presetOpen}
  <Modal
    label={t('report.filter.savePreset')}
    width={440}
    onbackdrop={() => (presetOpen = false)}
    bindings={[
      { keys: 'escape', handler: () => (presetOpen = false), legend: 'legend.cancel' },
      { keys: 'f5', handler: () => void savePreset(), legend: 'legend.save' },
    ]}
  >
    <div class="dialog">
      <h2>{t('report.filter.savePreset')}</h2>
      <label>
        <span class="th">{t('report.filter.presetName')}</span>
        <input class="input" data-autofocus bind:value={presetName} />
      </label>
      <p class="error" role="alert">{presetError}</p>
      <div class="actions">
        <button class="btn" onclick={() => (presetOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" onclick={() => void savePreset()}>
          {t('common.save')}
        </button>
      </div>
    </div>
  </Modal>
{/if}

{#if vm.preview}
  <PrintPreview
    preview={vm.preview}
    onprint={doPrint}
    onpreview={doPreview}
    onclose={() => (vm.preview = null)}
  />
{/if}

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-width: 0;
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
  .small {
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .filters {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    align-items: end;
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .filters label.grow {
    grid-column: span 2;
  }
  .filters label.check {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-2);
    min-height: 2.25rem;
  }
  .filters input.num {
    max-width: 7rem;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    font-size: var(--fs-small);
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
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
    z-index: 1;
  }
  tfoot td {
    position: sticky;
    bottom: 0;
    background: var(--surface-2);
    font-weight: 600;
    border-top: 1px solid var(--border-strong);
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tr.linked {
    cursor: pointer;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .loading {
    padding: var(--sp-6);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-5);
  }
  .dialog h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .dialog label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
</style>
