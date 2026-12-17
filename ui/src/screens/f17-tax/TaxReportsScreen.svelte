<script lang="ts">
  // Tax reports (F17-FR-007): output tax by code and rate, input tax, and the summary for a period
  // (output less recoverable input, with the turnover levy beside it). The register reports in F18
  // stay the place to export; F10 opens them.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { TaxReport, TaxReportLine, TaxSummary } from '../../lib/api/contract/tax';
  import { isApiError } from '../../lib/api/transport';
  import { formatMoney, todayColombo } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { openScreen } from '../../lib/shell/navigation';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { ledgerErrorKey } from '../f16-ledger/ledger.logic';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { formatRate, kindLabelKey, monthStart } from './tax.logic';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  const canView = $derived(session.can('gl.view'));

  let from = $state(monthStart(today));
  let to = $state(today);
  let output = $state.raw<TaxReport | null>(null);
  let input = $state.raw<TaxReport | null>(null);
  let summary = $state.raw<TaxSummary | null>(null);
  let error = $state('');

  onMount(() => {
    void run();
  });

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('tax.error.generic');
  }

  /** The report period must read in order: the backend refuses a reversed range. */
  async function run(): Promise<void> {
    error = '';
    if (from > to) {
      error = t('tax.reports.badRange');
      return;
    }
    try {
      const range = { from, to };
      const [o, i, s] = await Promise.all([
        api.tax.reportOutput(range),
        api.tax.reportInput(range),
        api.tax.reportSummary(range),
      ]);
      output = o;
      input = i;
      summary = s;
    } catch (e) {
      error = failure(e);
    }
  }

  function openF18(): void {
    void openScreen('reports.index', {}, t('menu.reports.index'));
  }

  $effect(() =>
    keys.mount('screen', [
      { keys: 'f5', handler: () => void run(), legend: 'legend.runReport' },
      { keys: 'f10', handler: openF18, legend: 'tax.legend.reports' },
    ]),
  );
</script>

<section class="page">
  <header class="head">
    <h1>{t('tax.reports.title')}</h1>
    <div class="actions">
      <button class="btn" disabled={!canView} onclick={() => void run()}>
        {t('legend.runReport')} <kbd>F5</kbd>
      </button>
      <button class="btn" onclick={openF18}>{t('tax.legend.reports')} <kbd>F10</kbd></button>
    </div>
  </header>

  <ErrorPanel message={error} />
  {#if !canView}<p class="hint">{t('tax.reports.noAccess')}</p>{/if}

  <div class="form-grid">
    <DateInput
      label={t('tax.reports.from')}
      value={from}
      businessDate={today}
      onchange={(v) => (from = v)}
    />
    <DateInput
      label={t('tax.reports.to')}
      value={to}
      businessDate={today}
      onchange={(v) => (to = v)}
    />
  </div>

  {#if summary}
    <div class="tiles" data-testid="tax-summary">
      <div class="tile">
        <span>{t('tax.reports.outputTax')}</span><strong>{formatMoney(summary.output_tax)}</strong>
      </div>
      <div class="tile">
        <span>{t('tax.reports.inputTax')}</span><strong>
          {formatMoney(summary.recoverable_input_tax)}
        </strong>
      </div>
      <div class="tile">
        <span>{t('tax.reports.netPayable')}</span><strong>
          {formatMoney(summary.net_payable)}
        </strong>
      </div>
      <div class="tile">
        <span>{t('tax.reports.nonRecoverable')}</span><strong>
          {formatMoney(summary.non_recoverable_input_tax)}
        </strong>
      </div>
      <div class="tile">
        <span>{t('tax.reports.levy')}</span><strong>{formatMoney(summary.turnover_levy)}</strong>
      </div>
    </div>
  {/if}

  {#each [{ title: 'tax.reports.outputTitle', report: output }, { title: 'tax.reports.inputTitle', report: input }] as block (block.title)}
    <h2>{t(block.title)}</h2>
    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('tax.codes.col.code')}</th>
            <th>{t('tax.codes.col.kind')}</th>
            <th>{t('tax.codes.col.rate')}</th>
            <th class="num">{t('tax.reports.taxable')}</th>
            <th class="num">{t('tax.reports.tax')}</th>
          </tr>
        </thead>
        <tbody>
          {#each block.report?.lines ?? [] as line, i (i)}
            {@const row = line as TaxReportLine}
            <tr>
              <td class="mono">{row.code}</td>
              <td>{t(kindLabelKey(row.kind))}</td>
              <td>{formatRate(row.rate_bp)} %</td>
              <td class="num">{formatMoney(row.taxable_total)}</td>
              <td class="num">{formatMoney(row.tax_total)}</td>
            </tr>
          {:else}
            <tr><td colspan="5" class="empty">{t('tax.reports.empty')}</td></tr>
          {/each}
        </tbody>
        {#if block.report}
          <tfoot>
            <tr>
              <td colspan="3">{t('tax.reports.total')}</td>
              <td class="num">{formatMoney(block.report.taxable_total)}</td>
              <td class="num">{formatMoney(block.report.tax_total)}</td>
            </tr>
          </tfoot>
        {/if}
      </table>
    </div>
  {/each}
</section>
