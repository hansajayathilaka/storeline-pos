<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { FiscalYear, GlPeriod, YearClosePreview } from '../../lib/api/contract/ledger';
  import type { Warning } from '../../lib/api/generated/Warning';
  import { isApiError } from '../../lib/api/transport';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { formatMoney } from '../../lib/format/money';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { periodKeys } from './periods.keys';
  import {
    type PeriodPermissions,
    canClosePeriod,
    canReopenPeriod,
    canStartYearClose,
    clampCursor,
    closedCount,
    orderedChecks,
    periodsErrorKey,
    refusedWarnings,
    reopenReasonIsValid,
    startYearIsValid,
    statusKey,
    warningText,
    yearCloseReady,
  } from './periods.logic';

  // The periods screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const perms = $derived<PeriodPermissions>({
    view: session.can('gl.view'),
    close: session.can('gl.period.close'),
    reopen: session.can('gl.period.reopen'),
    setup: session.can('gl.accounts.manage'),
    yearClose: session.can('gl.year.close'),
  });

  let years = $state.raw<FiscalYear[]>([]);
  let yearCursor = $state(0);
  let periodCursor = $state(0);
  let error = $state('');
  let selectedOnce = false;

  const year = $derived<FiscalYear | null>(years[yearCursor] ?? null);
  const period = $derived<GlPeriod | null>(year?.periods[periodCursor] ?? null);

  /** The open dialog. A period close can come back with warnings to acknowledge. */
  type Dialog =
    | { mode: 'close'; period: GlPeriod; warnings: Warning[] }
    | { mode: 'reopen'; period: GlPeriod }
    | { mode: 'year'; year: FiscalYear; preview: YearClosePreview | null }
    | { mode: 'new-year' };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let busy = $state(false);
  let reason = $state('');
  let startYear = $state(new Date().getFullYear());
  let typedName = $state('');
  let acks = $state.raw<Set<string>>(new Set());

  const yearDialog = $derived(dialog && dialog.mode === 'year' ? dialog : null);

  onMount(() => void run());

  async function run(): Promise<void> {
    error = '';
    try {
      const res = await api.periods.list({});
      years = res.fiscal_years;
      if (!selectedOnce) {
        const open = years.findIndex((y) => y.status === 'OPEN');
        yearCursor = open >= 0 ? open : Math.max(0, years.length - 1);
        selectedOnce = true;
      }
      yearCursor = clampCursor(yearCursor, years.length);
      periodCursor = clampCursor(periodCursor, year?.periods.length ?? 0);
    } catch (e) {
      error = failure(e);
    }
  }

  function failure(e: unknown): string {
    const key = periodsErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('ledger.error.generic');
  }

  function moveYear(delta: number): void {
    yearCursor = clampCursor(yearCursor + delta, years.length);
    periodCursor = 0;
  }

  function movePeriod(delta: number): void {
    periodCursor = clampCursor(periodCursor + delta, year?.periods.length ?? 0);
  }

  function toggleAck(key: string, on: boolean): void {
    const next = new Set(acks);
    if (on) next.add(key);
    else next.delete(key);
    acks = next;
  }

  // ---- period close and reopen

  function startClose(): void {
    if (!period || !year || !canClosePeriod(period, year, perms)) return;
    void closeWith(period, []);
  }

  /** Close with the acknowledged warnings. A refusal that lists warnings opens the acknowledgement. */
  async function closeWith(p: GlPeriod, acknowledged: string[]): Promise<void> {
    busy = true;
    try {
      await api.periods.close({ period_id: p.id, acknowledged_warnings: acknowledged });
      dialog = null;
      toasts.show(t('ledger.periods.closed', { no: String(p.period_no) }));
      await run();
    } catch (e) {
      const warnings = refusedWarnings(e);
      if (warnings.length > 0 && acknowledged.length === 0) {
        acks = new Set();
        dialog = { mode: 'close', period: p, warnings };
        dialogError = '';
      } else {
        dialog = null;
        error = failure(e);
      }
    } finally {
      busy = false;
    }
  }

  function startReopen(): void {
    if (!period || !year || !canReopenPeriod(period, year, perms)) return;
    reason = '';
    dialogError = '';
    dialog = { mode: 'reopen', period };
  }

  async function confirmReopen(p: GlPeriod): Promise<void> {
    if (!reopenReasonIsValid(reason)) {
      dialogError = t('ledger.periods.error.reasonRequired');
      return;
    }
    busy = true;
    try {
      await api.periods.reopen({ period_id: p.id, reason: reason.trim() });
      dialog = null;
      toasts.show(t('ledger.periods.reopened', { no: String(p.period_no) }));
      await run();
    } catch (e) {
      dialogError = failure(e);
    } finally {
      busy = false;
    }
  }

  // ---- year-end close (F16-FR-042)

  async function startYearClose(): Promise<void> {
    if (!year || !canStartYearClose(year, perms)) return;
    typedName = '';
    acks = new Set();
    dialogError = '';
    const target = year;
    dialog = { mode: 'year', year: target, preview: null };
    try {
      const preview = await api.yearClose.preview({ fiscal_year_id: target.id });
      dialog = { mode: 'year', year: target, preview };
    } catch (e) {
      dialogError = failure(e);
    }
  }

  const ids = new RequestIds();

  async function confirmYearClose(d: {
    year: FiscalYear;
    preview: YearClosePreview;
  }): Promise<void> {
    if (!yearCloseReady(d.preview, acks, typedName, d.year.name)) {
      dialogError = t('ledger.periods.error.notReady');
      return;
    }
    busy = true;
    try {
      const body = { fiscal_year_id: d.year.id, acknowledged_warnings: [...acks] };
      const res = await ids.send('close', body, (id) =>
        api.yearClose.close({ client_request_id: id, ...body }),
      );
      dialog = null;
      toasts.show(
        t('ledger.periods.yearClosed', {
          name: d.year.name,
          amount: formatMoney(Math.abs(res.net_profit)),
        }),
      );
      await run();
    } catch (e) {
      dialogError = failure(e);
    } finally {
      busy = false;
    }
  }

  // ---- new fiscal year

  function startNewYear(): void {
    if (!perms.setup) return;
    const last = years[years.length - 1];
    startYear = last ? Number(last.start_date.slice(0, 4)) + 1 : new Date().getFullYear();
    dialogError = '';
    dialog = { mode: 'new-year' };
  }

  async function confirmNewYear(): Promise<void> {
    const first = Number(startYear);
    if (!startYearIsValid(first)) {
      dialogError = t('ledger.periods.error.startYear');
      return;
    }
    busy = true;
    try {
      await ids.send('setup', first, (id) =>
        api.periods.setup({ client_request_id: id, start_year: first }),
      );
      dialog = null;
      toasts.show(t('ledger.periods.created'));
      await run();
    } catch (e) {
      dialogError = failure(e);
    } finally {
      busy = false;
    }
  }

  function confirmDialog(): void {
    if (!dialog || busy) return;
    const d = dialog;
    if (d.mode === 'close') void closeWith(d.period, [...acks]);
    else if (d.mode === 'reopen') void confirmReopen(d.period);
    else if (d.mode === 'year') {
      if (d.preview) void confirmYearClose({ year: d.year, preview: d.preview });
    } else void confirmNewYear();
  }

  $effect(() =>
    keys.mount(
      'screen',
      periodKeys({
        movePeriod,
        moveYear,
        run: () => void run(),
        newYear: startNewYear,
        closePeriod: startClose,
        reopenPeriod: startReopen,
        yearClose: () => void startYearClose(),
      }),
    ),
  );
  $effect(() =>
    keys.mount(
      'dialog',
      dialog
        ? [
            {
              keys: 'escape',
              handler: () => ((dialog = null), true),
              legend: 'legend.close',
            },
            { keys: 'f2', handler: () => (confirmDialog(), true), legend: 'legend.save' },
          ]
        : [],
    ),
  );
</script>

<section class="page">
  <header class="head">
    <h1>{t('ledger.periods.title')}</h1>
    <span class="hint">{t('ledger.periods.hint')}</span>
  </header>
  <ErrorPanel message={error} />

  {#if !perms.view}
    <p class="hint">{t('ledger.periods.noAccess')}</p>
  {:else}
    <div class="tablewrap years">
      <table>
        <thead>
          <tr>
            <th>{t('ledger.periods.year')}</th>
            <th>{t('ledger.periods.yearStatus')}</th>
            <th>{t('ledger.periods.closedCount')}</th>
            <th>{t('ledger.periods.range')}</th>
          </tr>
        </thead>
        <tbody>
          {#each years as y, i (y.id)}
            <tr
              class:selected={i === yearCursor}
              onclick={() => ((yearCursor = i), (periodCursor = 0))}
            >
              <td>{y.name}</td>
              <td>{t(statusKey(y.status))}</td>
              <td>{closedCount(y)} / {y.periods.length}</td>
              <td>{y.start_date} – {y.end_date}</td>
            </tr>
          {:else}
            <tr><td colspan="4" class="empty">{t('ledger.periods.noYears')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>

    {#if year?.status === 'LOCKED'}
      <p class="locked" data-testid="year-locked">{t('ledger.periods.lockedNote')}</p>
    {/if}

    <div class="tablewrap">
      <table data-testid="periods-table">
        <thead>
          <tr>
            <th>{t('ledger.periods.no')}</th>
            <th>{t('ledger.periods.start')}</th>
            <th>{t('ledger.periods.end')}</th>
            <th>{t('ledger.periods.status')}</th>
            <th>{t('ledger.periods.closedAt')}</th>
            <th>{t('ledger.periods.reopenedCol')}</th>
          </tr>
        </thead>
        <tbody>
          {#each year?.periods ?? [] as p, i (p.id)}
            <tr
              class:selected={i === periodCursor}
              onclick={() => (periodCursor = i)}
              ondblclick={startClose}
            >
              <td>{p.period_no}</td>
              <td>{p.start_date}</td>
              <td>{p.end_date}</td>
              <td>{t(statusKey(p.status))}</td>
              <td>{p.closed_at ?? ''}</td>
              <td>{p.reopen_reason ?? ''}</td>
            </tr>
          {:else}
            <tr><td colspan="6" class="empty">{t('ledger.periods.noPeriods')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>

    <p class="hint">
      {#if year && period}
        {#if canClosePeriod(period, year, perms)}{t('ledger.periods.canClose')}{/if}
        {#if canReopenPeriod(period, year, perms)}{t('ledger.periods.canReopen')}{/if}
      {/if}
      {#if year && canStartYearClose(year, perms)}{t('ledger.periods.canYearClose')}{/if}
    </p>
  {/if}
</section>

{#snippet ackList(list: Warning[])}
  {#each list as w (w.key)}
    {@const text = warningText(w)}
    <label class="check">
      <input
        type="checkbox"
        checked={acks.has(w.key)}
        onchange={(e) => toggleAck(w.key, e.currentTarget.checked)}
        data-testid="ack-{w.key}"
      />
      {t(text.key, text.params)}
    </label>
  {/each}
{/snippet}

{#if dialog}
  {#if dialog.mode === 'close'}
    <Modal
      label={t('ledger.periods.closeTitle', { no: String(dialog.period.period_no) })}
      width={520}
      onbackdrop={() => (dialog = null)}
    >
      <div class="form">
        <ErrorPanel message={dialogError} />
        <p>{t('ledger.periods.closeWarnings')}</p>
        {@render ackList(dialog.warnings)}
        <div class="actions">
          <button type="button" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
          <button
            type="button"
            class="primary"
            disabled={busy || dialog.warnings.some((w) => !acks.has(w.key))}
            onclick={confirmDialog}
          >
            {t('ledger.periods.closeAction')}
          </button>
        </div>
      </div>
    </Modal>
  {:else if dialog.mode === 'reopen'}
    <Modal
      label={t('ledger.periods.reopenTitle', { no: String(dialog.period.period_no) })}
      width={480}
      onbackdrop={() => (dialog = null)}
    >
      <div class="form">
        <ErrorPanel message={dialogError} />
        <label>
          {t('ledger.periods.reason')}
          <input bind:value={reason} data-testid="reopen-reason" />
        </label>
        <div class="actions">
          <button type="button" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
          <button type="button" class="primary" disabled={busy} onclick={confirmDialog}>
            {t('ledger.periods.reopenAction')}
          </button>
        </div>
      </div>
    </Modal>
  {:else if yearDialog}
    <Modal
      label={t('ledger.periods.yearCloseTitle', { name: yearDialog.year.name })}
      width={640}
      onbackdrop={() => (dialog = null)}
    >
      <div class="form" data-testid="year-close-wizard">
        <ErrorPanel message={dialogError} />
        {#if !yearDialog.preview}
          <p class="hint">{t('ledger.periods.checking')}</p>
        {:else}
          {@const preview = yearDialog.preview}
          <ol class="checks">
            {#each orderedChecks(preview) as c (c.key)}
              <li class:ok={c.passed} class:bad={!c.passed}>
                <span aria-hidden="true">{c.passed ? '✓' : '✗'}</span>
                {t(c.labelKey)}
              </li>
            {/each}
          </ol>
          <dl class="figures">
            <dt>
              {preview.net_profit < 0 ? t('ledger.periods.loss') : t('ledger.periods.profit')}
            </dt>
            <dd>{formatMoney(Math.abs(preview.net_profit))}</dd>
            <dt>{t('ledger.periods.drawings')}</dt>
            <dd>{formatMoney(preview.drawings_to_capital)}</dd>
            <dt>{t('ledger.periods.closingLines')}</dt>
            <dd>{preview.closing_line_count}</dd>
          </dl>
          {@render ackList(preview.warnings)}
          <label>
            {t('ledger.periods.typeToConfirm', { name: yearDialog.year.name })}
            <input bind:value={typedName} data-testid="year-confirm" autocomplete="off" />
          </label>
          <p class="hint">{t('ledger.periods.yearCloseNote')}</p>
        {/if}
        <div class="actions">
          <button type="button" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
          <button
            type="button"
            class="primary"
            data-testid="year-close-confirm"
            disabled={busy ||
              !yearDialog.preview ||
              !yearCloseReady(yearDialog.preview, acks, typedName, yearDialog.year.name)}
            onclick={confirmDialog}
          >
            {t('ledger.periods.yearCloseAction')}
          </button>
        </div>
      </div>
    </Modal>
  {:else if dialog.mode === 'new-year'}
    <Modal label={t('ledger.periods.newYearTitle')} width={420} onbackdrop={() => (dialog = null)}>
      <div class="form">
        <ErrorPanel message={dialogError} />
        <label>
          {t('ledger.periods.startYear')}
          <input inputmode="numeric" bind:value={startYear} data-testid="start-year" />
        </label>
        <div class="actions">
          <button type="button" onclick={() => (dialog = null)}>{t('common.cancel')}</button>
          <button type="button" class="primary" disabled={busy} onclick={confirmDialog}>
            {t('ledger.periods.createYear')}
          </button>
        </div>
      </div>
    </Modal>
  {/if}
{/if}

<style>
  .page {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  h1 {
    font-size: 1.1rem;
    margin: 0;
  }
  .tablewrap {
    overflow: auto;
    max-height: calc(100vh - 300px);
  }
  .tablewrap.years {
    max-height: 170px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    padding: 3px 8px;
    border-bottom: 1px solid var(--line, #ddd);
  }
  tr.selected {
    background: var(--focus-bg, #e8f0fe);
  }
  .empty,
  .hint {
    color: var(--muted, #666);
  }
  .locked {
    font-weight: 600;
    margin: 0;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .form label.check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .checks {
    margin: 0;
    padding-left: 0;
    list-style: none;
  }
  .checks li.bad {
    color: var(--danger, #b00020);
  }
  .checks li.ok {
    color: var(--ok, #1b5e20);
  }
  .figures {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 2px 12px;
    margin: 0;
  }
  .figures dd {
    margin: 0;
    text-align: right;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
