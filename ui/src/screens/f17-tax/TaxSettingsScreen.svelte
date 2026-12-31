<script lang="ts">
  // Tax settings (F17-FR-001, FR-003, FR-009): the price basis, the invoice mode and switching tax
  // on from an effective date. The set-up is checked first (validate only); a problem list shows
  // what is missing (registration number, VAT code and its accounts, a rate in force, an open period).
  // The settlement voucher (F17 §8) clears the tax accounts into the bank or cash account.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { CashAccount, BankAccount } from '../../lib/api/types';
  import type { TaxSettingsView, TaxSettlementPreview } from '../../lib/api/contract/tax';
  import type { FieldError } from '../../lib/api/contract/common';
  import { isApiError } from '../../lib/api/transport';
  import { formatMoney, todayColombo } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { openScreen } from '../../lib/shell/navigation';
  import { ui } from '../../lib/shell/ui.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { ledgerErrorKey } from '../f16-ledger/ledger.logic';
  import { sideOptions } from '../f16-ledger/voucher.logic';
  import { firstOfNextMonth, settingsValid, settlementAccount } from './tax.logic';
  import type { ScreenProps } from '../../lib/shell/registry';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  const canEdit = $derived(session.can('settings.edit'));
  const canSettle = $derived(session.can('gl.voucher'));

  let settings = $state<TaxSettingsView | null>(null);
  let priceBasis = $state('INCLUSIVE');
  let invoiceMode = $state('ON_REQUEST');
  let effectiveFrom = $state(firstOfNextMonth(today));
  let problems = $state<FieldError[]>([]);
  let checked = $state(false);
  let error = $state('');
  let notice = $state('');

  let cashAccounts = $state.raw<CashAccount[]>([]);
  let bankAccounts = $state.raw<BankAccount[]>([]);

  /** The settlement dialog: the preview of the balances and the account the difference uses. */
  let settle = $state<{ preview: TaxSettlementPreview; side: string; narration: string } | null>(
    null,
  );
  let settleError = $state('');
  let settleDone = $state('');

  const sides = $derived(sideOptions(cashAccounts, bankAccounts));

  onMount(() => {
    void load();
    void api.cashAccounts.list({ include_inactive: false }).then(
      (list) => (cashAccounts = list),
      () => (cashAccounts = []),
    );
    void api.bankAccounts.list({ include_inactive: false }).then(
      (list) => (bankAccounts = list),
      () => (bankAccounts = []),
    );
  });

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('tax.error.generic');
  }

  async function load(): Promise<void> {
    error = '';
    try {
      const s = await api.tax.settings();
      settings = s;
      priceBasis = s.price_basis;
      invoiceMode = s.invoice_mode;
    } catch (e) {
      error = failure(e);
    }
  }

  async function saveSettings(): Promise<void> {
    if (!canEdit || !settingsValid(priceBasis, invoiceMode)) return;
    error = '';
    notice = '';
    try {
      settings = await api.tax.updateSettings({
        price_basis: priceBasis,
        invoice_mode: invoiceMode,
      });
      notice = t('tax.settings.saved');
      toasts.show(t('tax.settings.saved'));
    } catch (e) {
      error = failure(e);
    }
  }

  /** F17-FR-009: the set-up is checked without switching tax on. */
  async function check(): Promise<void> {
    if (!canEdit || !inputsReady()) return;
    error = '';
    try {
      const res = await api.tax.enable({ effective_from: effectiveFrom, validate_only: true });
      problems = res.errors;
      checked = true;
      notice = problems.length === 0 ? t('tax.enable.ready') : '';
    } catch (e) {
      error = failure(e);
    }
  }

  async function turnOn(): Promise<void> {
    if (!canEdit || !checked || problems.length > 0 || !inputsReady()) return;
    const yes = await ui.confirm(
      t('tax.enable.confirmTitle'),
      t('tax.enable.confirm', { date: effectiveFrom }),
    );
    if (!yes) return;
    error = '';
    try {
      const res = await api.tax.enable({ effective_from: effectiveFrom, validate_only: false });
      problems = res.errors;
      if (res.enabled) {
        settings = res.settings;
        notice = t('tax.enable.on');
        checked = false;
      }
    } catch (e) {
      error = failure(e);
    }
  }

  async function turnOff(): Promise<void> {
    if (!canEdit || !settings?.enabled) return;
    const yes = await ui.confirm(t('tax.disable.confirmTitle'), t('tax.disable.confirm'));
    if (!yes) return;
    try {
      settings = await api.tax.disable();
      notice = t('tax.disable.done');
      problems = [];
      checked = false;
    } catch (e) {
      error = failure(e);
    }
  }

  /** F17 §8: the balances a settlement would clear, as of today. Writes nothing. */
  async function openSettle(): Promise<void> {
    if (!canSettle) return;
    error = '';
    settleError = '';
    settleDone = '';
    try {
      const preview = await api.tax.settlementPreview({});
      settle = { preview, side: '', narration: '' };
    } catch (e) {
      error = failure(e);
    }
  }

  const ids = new RequestIds();

  async function postSettle(): Promise<void> {
    if (!settle) return;
    const account = settlementAccount(settle.side);
    if (settle.preview.difference !== 0 && !account) {
      settleError = t('tax.settle.needAccount');
      return;
    }
    try {
      const body = {
        ...(settle.preview.difference !== 0 && account ? account : {}),
        ...(settle.narration.trim() ? { narration: settle.narration.trim() } : {}),
      };
      const entry = await ids.send('settle', body, (id) =>
        api.tax.settle({ client_request_id: id, ...body }),
      );
      settleDone = t('tax.settle.posted', { number: entry.number });
      settle = null;
      notice = settleDone;
    } catch (e) {
      settleError = failure(e);
    }
  }

  function openReports(): void {
    void openScreen('reports.tax', {}, t('tax.reports.title'));
  }

  $effect(() =>
    keys.mount('screen', [
      { keys: 'f2', handler: () => void saveSettings(), legend: 'legend.save' },
      { keys: 'f5', handler: () => void check(), legend: 'tax.legend.check' },
      { keys: 'f7', handler: () => void turnOn(), legend: 'tax.legend.on' },
      { keys: 'f8', handler: () => void turnOff(), legend: 'tax.legend.off' },
      { keys: 'f9', handler: () => void openSettle(), legend: 'tax.legend.settle' },
      { keys: 'f10', handler: openReports, legend: 'tax.legend.reports' },
    ]),
  );

  $effect(() =>
    keys.mount(
      'dialog',
      settle
        ? [
            { keys: 'escape', handler: () => ((settle = null), true), legend: 'legend.close' },
            { keys: 'f2', handler: () => (void postSettle(), true), legend: 'legend.save' },
          ]
        : [],
    ),
  );
</script>

<section class="page">
  <header class="head">
    <h1>{t('tax.settings.title')}</h1>
    <div class="actions">
      <button class="btn" disabled={!canEdit} onclick={() => void saveSettings()}>
        {t('legend.save')} <kbd>F2</kbd>
      </button>
      <button class="btn" disabled={!canEdit} onclick={() => void check()}>
        {t('tax.legend.check')} <kbd>F5</kbd>
      </button>
      <button
        class="btn"
        disabled={!canEdit || !checked || problems.length > 0 || settings?.enabled}
        onclick={() => void turnOn()}
      >
        {t('tax.legend.on')} <kbd>F7</kbd>
      </button>
      <button class="btn" disabled={!canEdit || !settings?.enabled} onclick={() => void turnOff()}>
        {t('tax.legend.off')} <kbd>F8</kbd>
      </button>
      <button class="btn" disabled={!canSettle} onclick={() => void openSettle()}>
        {t('tax.legend.settle')} <kbd>F9</kbd>
      </button>
      <button class="btn" onclick={openReports}>{t('tax.legend.reports')} <kbd>F10</kbd></button>
    </div>
  </header>

  <ErrorPanel message={error} />
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if !canEdit}<p class="hint">{t('tax.readOnly')}</p>{/if}

  {#if settings}
    <div class="form-grid">
      <label>
        {t('tax.settings.enabled')}
        <input
          type="text"
          value={settings.enabled ? t('legend.yes') : t('legend.no')}
          readonly
          data-testid="tax-enabled"
        />
      </label>
      <label>
        {t('tax.settings.effectiveFrom')}
        <input type="text" value={settings.effective_from ?? ''} readonly />
      </label>
      <label>
        {t('tax.settings.priceBasis')}
        <select bind:value={priceBasis} disabled={!canEdit} data-testid="tax-price-basis">
          <option value="INCLUSIVE">{t('tax.settings.inclusive')}</option>
          <option value="EXCLUSIVE">{t('tax.settings.exclusive')}</option>
        </select>
      </label>
      <label>
        {t('tax.settings.invoiceMode')}
        <select bind:value={invoiceMode} disabled={!canEdit} data-testid="tax-invoice-mode">
          <option value="ON_REQUEST">{t('tax.settings.onRequest')}</option>
          <option value="ALL">{t('tax.settings.all')}</option>
        </select>
      </label>
    </div>
  {/if}

  <h2>{t('tax.enable.title')}</h2>
  <div class="form-grid">
    <DateInput
      label={t('tax.enable.effectiveFrom')}
      value={effectiveFrom}
      businessDate={today}
      disabled={!canEdit || !!settings?.enabled}
      onchange={(v) => {
        effectiveFrom = v;
        checked = false;
      }}
    />
  </div>
  {#if checked}
    {#if problems.length === 0}
      <p class="notice" role="status">{t('tax.enable.ready')}</p>
    {:else}
      <ul class="problems" data-testid="tax-problems">
        {#each problems as p, i (i)}
          <li>{p.message}</li>
        {/each}
      </ul>
    {/if}
  {/if}
  <p class="hint">{t('tax.enable.hint')}</p>

  {#if settleDone}<p class="notice" role="status">{settleDone}</p>{/if}
</section>

{#if settle}
  <Modal label={t('tax.settle.title')} width={560} onbackdrop={() => (settle = null)}>
    <div class="form">
      <ErrorPanel message={settleError} />
      <p data-testid="tax-settle-preview">
        {t('tax.settle.output')}: {formatMoney(settle.preview.output_payable)} ·
        {t('tax.settle.input')}: {formatMoney(settle.preview.input_recoverable)} ·
        {t('tax.settle.difference')}: {formatMoney(settle.preview.difference)}
      </p>
      {#if settle.preview.difference === 0}
        <p>
          {settle.preview.output_payable === 0 && settle.preview.input_recoverable === 0
            ? t('tax.settle.nothing')
            : t('tax.settle.even')}
        </p>
      {:else}
        <label>
          {settle.preview.difference > 0 ? t('tax.settle.payFrom') : t('tax.settle.receiveInto')}
          <select bind:value={settle.side} data-testid="tax-settle-side">
            <option value="">{t('voucher.pickAccount')}</option>
            {#each sides as s (s.value)}
              <option value={s.value}>{s.label}</option>
            {/each}
          </select>
        </label>
      {/if}
      <label>
        {t('voucher.narration')}
        <input bind:value={settle.narration} maxlength="200" />
      </label>
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (settle = null)}>{t('legend.close')}</button>
      <button class="btn primary" disabled={!canSettle} onclick={() => void postSettle()}>
        {t('tax.settle.post')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{/if}
