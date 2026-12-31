<script lang="ts">
  // Tax codes and rates (F17-FR-002, FR-008): the codes with their kind and accounts, and their
  // rates. A rate is appended from an effective date and never changed in place; a code is
  // deactivated, not deleted. The code and its kind are fixed once created.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { GlAccount } from '../../lib/api/types';
  import type { TaxCode } from '../../lib/api/contract/tax';
  import { isApiError } from '../../lib/api/transport';
  import { todayColombo } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { ledgerErrorKey } from '../f16-ledger/ledger.logic';
  import type { ScreenProps } from '../../lib/shell/registry';
  import {
    TAX_KINDS,
    checkTaxCodeForm,
    emptyTaxCodeForm,
    formatRate,
    kindLabelKey,
    kindTakesRate,
    percentToBasisPoints,
    rateInForce,
    type TaxCodeForm,
  } from './tax.logic';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  const canEdit = $derived(session.can('settings.edit'));

  let codes = $state.raw<TaxCode[]>([]);
  let taxAccounts = $state.raw<GlAccount[]>([]);
  let includeInactive = $state(false);
  let cursor = $state(0);
  let error = $state('');
  let notice = $state('');

  type Dialog = { mode: 'new' } | { mode: 'edit'; code: TaxCode } | { mode: 'rate'; code: TaxCode };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let form = $state<TaxCodeForm>(emptyTaxCodeForm());
  let rateFrom = $state(today);
  let ratePercent = $state('');

  const selected = $derived(codes[cursor] ?? null);
  /** Accounts a code posts its tax to: the TAX control accounts (F16 posting map). */
  const accountChoices = $derived(
    taxAccounts.map((a) => ({ id: a.id, label: `${a.code} ${a.name}` })),
  );

  onMount(() => {
    void load();
    void api.gl.accounts({ include_inactive: false }).then(
      (res) => (taxAccounts = res.accounts.filter((a) => a.control_kind === 'TAX')),
      () => (taxAccounts = []),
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
      const res = await api.tax.codes({ include_inactive: includeInactive });
      codes = res.codes;
      cursor = Math.min(cursor, Math.max(0, codes.length - 1));
    } catch (e) {
      error = failure(e);
    }
  }

  function rateNow(code: TaxCode): string {
    const bp = rateInForce(code.rates, today);
    return bp === null ? '—' : `${formatRate(bp)} %`;
  }

  function moveCursor(delta: number): void {
    cursor = Math.max(0, Math.min(codes.length - 1, cursor + delta));
  }

  function openNew(): void {
    if (!canEdit) return;
    form = emptyTaxCodeForm();
    dialogError = '';
    dialog = { mode: 'new' };
  }

  function openEdit(): void {
    const row = selected;
    if (!row || !canEdit) return;
    form = {
      code: row.code,
      name: row.name,
      kind: row.kind,
      outputAccountId: row.output_account_id ? String(row.output_account_id) : '',
      inputAccountId: row.input_account_id ? String(row.input_account_id) : '',
      recoverable: row.recoverable,
      active: row.is_active,
    };
    dialogError = '';
    dialog = { mode: 'edit', code: row };
  }

  function openRate(): void {
    const row = selected;
    if (!row || !canEdit || !kindTakesRate(row.kind)) return;
    rateFrom = today;
    ratePercent = '';
    dialogError = '';
    dialog = { mode: 'rate', code: row };
  }

  const ids = new RequestIds();

  function accountOrUndefined(text: string): number | undefined {
    return text === '' ? undefined : Number(text);
  }

  async function save(): Promise<void> {
    const d = dialog;
    if (!d || d.mode === 'rate') return;
    const problem = checkTaxCodeForm(form, d.mode === 'new');
    if (problem) {
      dialogError = t(problem);
      return;
    }
    try {
      if (d.mode === 'new') {
        const body = {
          code: form.code.trim(),
          name: form.name.trim(),
          kind: form.kind,
          output_account_id: accountOrUndefined(form.outputAccountId),
          input_account_id: accountOrUndefined(form.inputAccountId),
          recoverable: form.recoverable,
        };
        await ids.send('code', body, (id) =>
          api.tax.createCode({ client_request_id: id, ...body }),
        );
      } else {
        await api.tax.updateCode({
          id: d.code.id,
          name: form.name.trim(),
          output_account_id: accountOrUndefined(form.outputAccountId),
          input_account_id: accountOrUndefined(form.inputAccountId),
          recoverable: form.recoverable,
          is_active: form.active,
        });
      }
      dialog = null;
      toasts.show(t('tax.codes.saved'));
      await load();
    } catch (e) {
      dialogError = failure(e);
    }
  }

  async function saveRate(): Promise<void> {
    const d = dialog;
    if (d?.mode !== 'rate' || !inputsReady()) return;
    const bp = percentToBasisPoints(ratePercent);
    if (bp === null) {
      dialogError = t('tax.error.rate');
      return;
    }
    try {
      const body = { tax_code_id: d.code.id, effective_from: rateFrom, rate_bp: bp };
      await ids.send('rate', body, (id) => api.tax.addRate({ client_request_id: id, ...body }));
      dialog = null;
      toasts.show(t('tax.codes.rateAdded'));
      await load();
    } catch (e) {
      dialogError = failure(e);
    }
  }

  async function deactivate(): Promise<void> {
    const row = selected;
    if (!row || !canEdit || !row.is_active) return;
    const yes = await ui.confirm(
      t('tax.codes.deactivateTitle'),
      t('tax.codes.deactivateConfirm', { code: row.code }),
    );
    if (!yes) return;
    try {
      await api.tax.deactivateCode({ id: row.id });
      notice = t('tax.codes.deactivated', { code: row.code });
      await load();
    } catch (e) {
      error = failure(e);
    }
  }

  $effect(() =>
    keys.mount('screen', [
      { keys: 'arrowdown', handler: () => moveCursor(1), legend: 'legend.move', display: '↑↓' },
      { keys: 'arrowup', handler: () => moveCursor(-1) },
      { keys: 'f5', handler: () => void load(), legend: 'legend.runReport' },
      { keys: 'f6', handler: openNew, legend: 'legend.new' },
      { keys: 'f4', handler: openEdit, legend: 'legend.edit' },
      { keys: 'f7', handler: openRate, legend: 'tax.legend.rate' },
      { keys: 'f8', handler: () => void deactivate(), legend: 'tax.legend.deactivate' },
    ]),
  );

  $effect(() =>
    keys.mount(
      'dialog',
      dialog
        ? [
            { keys: 'escape', handler: () => ((dialog = null), true), legend: 'legend.close' },
            {
              keys: 'f2',
              handler: () => (void (dialog?.mode === 'rate' ? saveRate() : save()), true),
              legend: 'legend.save',
            },
          ]
        : [],
    ),
  );
</script>

<section class="page">
  <header class="head">
    <h1>{t('tax.codes.title')}</h1>
    <div class="actions">
      <label class="check">
        <input type="checkbox" bind:checked={includeInactive} onchange={() => void load()} />
        {t('tax.codes.showInactive')}
      </label>
      <button class="btn" disabled={!canEdit} onclick={openNew}>
        {t('legend.new')} <kbd>F6</kbd>
      </button>
      <button class="btn" disabled={!canEdit || !selected} onclick={openEdit}>
        {t('legend.edit')} <kbd>F4</kbd>
      </button>
      <button
        class="btn"
        disabled={!canEdit || !selected || !kindTakesRate(selected.kind)}
        onclick={openRate}
      >
        {t('tax.legend.rate')} <kbd>F7</kbd>
      </button>
      <button
        class="btn"
        disabled={!canEdit || !selected?.is_active}
        onclick={() => void deactivate()}
      >
        {t('tax.legend.deactivate')} <kbd>F8</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={error} />
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if !canEdit}<p class="hint">{t('tax.codes.readOnly')}</p>{/if}

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('tax.codes.col.code')}</th>
          <th>{t('tax.codes.col.name')}</th>
          <th>{t('tax.codes.col.kind')}</th>
          <th>{t('tax.codes.col.rate')}</th>
          <th>{t('tax.codes.col.output')}</th>
          <th>{t('tax.codes.col.input')}</th>
          <th>{t('tax.codes.col.recoverable')}</th>
          <th>{t('tax.codes.col.active')}</th>
        </tr>
      </thead>
      <tbody>
        {#each codes as row, i (row.id)}
          <tr class:selected={i === cursor} onclick={() => (cursor = i)} ondblclick={openEdit}>
            <td class="mono">{row.code}</td>
            <td>{row.name}</td>
            <td>{t(kindLabelKey(row.kind))}</td>
            <td>{kindTakesRate(row.kind) ? rateNow(row) : '—'}</td>
            <td class="mono">
              {row.output_account_id
                ? (taxAccounts.find((a) => a.id === row.output_account_id)?.code ??
                  row.output_account_id)
                : '—'}
            </td>
            <td class="mono">
              {row.input_account_id
                ? (taxAccounts.find((a) => a.id === row.input_account_id)?.code ??
                  row.input_account_id)
                : '—'}
            </td>
            <td>{row.recoverable ? t('legend.yes') : t('legend.no')}</td>
            <td>{row.is_active ? t('legend.yes') : t('legend.no')}</td>
          </tr>
        {:else}
          <tr><td colspan="8" class="empty">{t('tax.codes.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="hint">{t('tax.codes.hint')}</p>
</section>

{#if dialog?.mode === 'new' || dialog?.mode === 'edit'}
  <Modal
    label={dialog.mode === 'new' ? t('tax.codes.newTitle') : t('tax.codes.editTitle')}
    width={600}
    onbackdrop={() => (dialog = null)}
  >
    <div class="form">
      <ErrorPanel message={dialogError} />
      <label>
        {t('tax.codes.col.code')}
        <input
          bind:value={form.code}
          maxlength="12"
          disabled={dialog.mode === 'edit'}
          data-testid="tax-code-code"
        />
      </label>
      <label>
        {t('tax.codes.col.name')}
        <input bind:value={form.name} maxlength="60" data-testid="tax-code-name" />
      </label>
      <label>
        {t('tax.codes.col.kind')}
        <select
          bind:value={form.kind}
          disabled={dialog.mode === 'edit'}
          data-testid="tax-code-kind"
        >
          {#each TAX_KINDS as k (k)}
            <option value={k}>{t(kindLabelKey(k))}</option>
          {/each}
        </select>
      </label>
      <label>
        {t('tax.codes.col.output')}
        <select bind:value={form.outputAccountId} data-testid="tax-code-output">
          <option value="">{t('voucher.pickAccount')}</option>
          {#each accountChoices as a (a.id)}
            <option value={a.id}>{a.label}</option>
          {/each}
        </select>
      </label>
      <label>
        {t('tax.codes.col.input')}
        <select bind:value={form.inputAccountId} data-testid="tax-code-input">
          <option value="">{t('voucher.pickAccount')}</option>
          {#each accountChoices as a (a.id)}
            <option value={a.id}>{a.label}</option>
          {/each}
        </select>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={form.recoverable} />
        {t('tax.codes.col.recoverable')}
      </label>
      {#if dialog.mode === 'edit'}
        <label class="check">
          <input type="checkbox" bind:checked={form.active} />
          {t('tax.codes.col.active')}
        </label>
      {/if}
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (dialog = null)}>{t('legend.close')}</button>
      <button class="btn primary" onclick={() => void save()}>
        {t('legend.save')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{:else if dialog?.mode === 'rate'}
  <Modal
    label={t('tax.codes.rateTitle', { code: dialog.code.code })}
    width={480}
    onbackdrop={() => (dialog = null)}
  >
    <div class="form">
      <ErrorPanel message={dialogError} />
      <DateInput
        label={t('tax.codes.rateFrom')}
        value={rateFrom}
        businessDate={today}
        onchange={(v) => (rateFrom = v)}
      />
      <label>
        {t('tax.codes.ratePercent')}
        <input inputmode="decimal" bind:value={ratePercent} data-testid="tax-rate-percent" />
      </label>
      <p class="hint">{t('tax.codes.rateHint')}</p>
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (dialog = null)}>{t('legend.close')}</button>
      <button class="btn primary" onclick={() => void saveRate()}>
        {t('legend.save')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{/if}
