<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type {
    ApOpenItem,
    GlAccount,
    SupplierNote,
    SupplierNoteKind,
    SupplierNoteLineInput,
  } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';

  interface Props {
    supplierId: number;
    /** The supplier's open invoices: a credit note line can settle one, by amount or by percentage. */
    openItems: ApOpenItem[];
    onclose: () => void;
    onposted: (note: SupplierNote) => void;
  }
  let { supplierId, openItems, onclose, onposted }: Props = $props();

  interface Row {
    description: string;
    amount: number;
    /** Percentage of the chosen invoice, 0–100 (sent as basis points). 0 means use the amount. */
    percent: number;
    owed_entry_id: number | null;
    /** The account the line posts to: a debit note line needs one, a credit note defaults. */
    gl_account_id: number | null;
  }

  function newRequestId(): string {
    const c = globalThis.crypto as Crypto | undefined;
    if (c && typeof c.randomUUID === 'function') return c.randomUUID();
    return `sn-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
  }

  // One request id per dialog opening: a repeated Save after a lost reply cannot post twice.
  const requestId = newRequestId();
  let kind = $state<SupplierNoteKind>('CREDIT');
  let reason = $state('');
  let rows = $state<Row[]>([newRow()]);
  let accounts = $state.raw<GlAccount[]>([]);
  let error = $state('');
  let busy = $state(false);

  const invoices = $derived(openItems.filter((i) => i.open_amount > 0));
  const total = $derived(rows.reduce((a, r) => a + lineAmount(r), 0));

  function newRow(): Row {
    return { description: '', amount: 0, percent: 0, owed_entry_id: null, gl_account_id: null };
  }

  /** A percentage line is worked out from its invoice's open amount; otherwise the amount is used. */
  function lineAmount(r: Row): number {
    if (r.percent <= 0) return r.amount;
    const item = openItems.find((i) => i.id === r.owed_entry_id);
    return item ? Math.round((item.open_amount * r.percent) / 100) : 0;
  }

  onMount(() => {
    api.gl
      .accounts({})
      .then((res) => {
        accounts = res.accounts.filter(
          (a) => a.is_active && !a.is_control && !a.is_cash && !a.is_bank,
        );
      })
      .catch(() => {
        accounts = [];
      });
  });

  function addRow(): void {
    rows = [...rows, newRow()];
  }

  function removeRow(index: number): void {
    if (rows.length > 1) rows = rows.filter((_, i) => i !== index);
  }

  function validate(): string {
    if (reason.trim() === '') return t('sup.note.reasonRequired');
    if (reason.trim().length > 200) return t('sup.note.reasonTooLong');
    const lines = rows.filter((r) => r.description.trim() !== '' || r.amount > 0 || r.percent > 0);
    if (lines.length === 0) return t('sup.note.linesRequired');
    for (const r of lines) {
      if (r.description.trim() === '') return t('note.lineDescriptionRequired');
      if (r.percent > 0 && r.owed_entry_id === null) return t('sup.note.percentNeedsInvoice');
      if (r.percent < 0 || r.percent > 100) return t('sup.note.percentRange');
      if (r.percent <= 0 && !(r.amount > 0)) return t('note.lineAmountRequired');
      if (kind === 'DEBIT' && r.gl_account_id === null) return t('note.accountRequired');
    }
    return '';
  }

  async function save(): Promise<void> {
    if (busy || !inputsReady()) return;
    error = validate();
    if (error !== '') return;
    const lines: SupplierNoteLineInput[] = rows
      .filter((r) => r.description.trim() !== '' || r.amount > 0 || r.percent > 0)
      .map((r) => {
        const line: SupplierNoteLineInput = { description: r.description.trim() };
        if (r.gl_account_id !== null) line.gl_account_id = r.gl_account_id;
        if (kind === 'CREDIT' && r.owed_entry_id !== null) line.owed_entry_id = r.owed_entry_id;
        if (kind === 'CREDIT' && r.percent > 0) line.percent_bp = Math.round(r.percent * 100);
        else line.amount = r.amount;
        return line;
      });
    busy = true;
    try {
      const res = await api.ap.note({
        client_request_id: requestId,
        kind,
        supplier_id: supplierId,
        reason: reason.trim(),
        lines,
      });
      onposted(res.note);
    } catch (e) {
      error = isApiError(e) ? e.message : t('sup.note.failed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('sup.note.title')}
  width={800}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'alt+s', handler: () => void save(), legend: 'legend.save' },
    { keys: 'alt+l', handler: addRow, legend: 'note.addLine' },
  ]}
>
  <div class="dialog">
    <h2>{t('sup.note.title')}</h2>
    <div class="row">
      <label>
        <span class="th">{t('note.kind')}</span>
        <select class="input" bind:value={kind} aria-label={t('note.kind')}>
          <option value="CREDIT">{t('sup.note.kindCredit')}</option>
          <option value="DEBIT">{t('sup.note.kindDebit')}</option>
        </select>
      </label>
      <label class="grow">
        <span class="th">{t('note.reason')}</span>
        <input class="input" bind:value={reason} data-autofocus maxlength="200" />
      </label>
    </div>

    <table class="lines">
      <thead>
        <tr>
          <th>{t('note.description')}</th>
          <th>{t('note.account')}</th>
          {#if kind === 'CREDIT'}
            <th>{t('sup.note.invoice')}</th>
            <th class="num">{t('sup.note.percent')}</th>
          {/if}
          <th class="num">{t('note.amount')}</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row, i (i)}
          <tr>
            <td>
              <input
                class="input"
                bind:value={row.description}
                aria-label={t('note.description')}
              />
            </td>
            <td>
              <select
                class="input"
                aria-label={t('note.account')}
                value={row.gl_account_id ?? ''}
                onchange={(e) => {
                  const v = (e.currentTarget as HTMLSelectElement).value;
                  row.gl_account_id = v === '' ? null : Number(v);
                }}
              >
                <option value="">
                  {kind === 'CREDIT' ? t('sup.note.accountDefault') : t('note.accountChoose')}
                </option>
                {#each accounts as a (a.id)}
                  <option value={a.id}>{a.code} · {a.name}</option>
                {/each}
              </select>
            </td>
            {#if kind === 'CREDIT'}
              <td>
                <select
                  class="input"
                  aria-label={t('sup.note.invoice')}
                  value={row.owed_entry_id ?? ''}
                  onchange={(e) => {
                    const v = (e.currentTarget as HTMLSelectElement).value;
                    row.owed_entry_id = v === '' ? null : Number(v);
                  }}
                >
                  <option value="">{t('note.noInvoice')}</option>
                  {#each invoices as inv (inv.id)}
                    <option value={inv.id}>
                      {inv.supplier_invoice_no || inv.doc_no} · {formatMoney(inv.open_amount)}
                    </option>
                  {/each}
                </select>
              </td>
              <td class="num">
                <input
                  class="input num"
                  type="number"
                  min="0"
                  max="100"
                  step="0.01"
                  aria-label={t('sup.note.percent')}
                  value={row.percent}
                  oninput={(e) => {
                    const v = Number((e.currentTarget as HTMLInputElement).value);
                    row.percent = Number.isFinite(v) ? v : 0;
                  }}
                />
              </td>
            {/if}
            <td class="num">
              {#if kind === 'CREDIT' && row.percent > 0}
                {formatMoney(lineAmount(row))}
              {:else}
                <MoneyInput
                  label={t('note.amount')}
                  value={row.amount}
                  onchange={(v) => (row.amount = v)}
                />
              {/if}
            </td>
            <td>
              <button
                class="btn"
                type="button"
                onclick={() => removeRow(i)}
                aria-label={t('note.removeLine')}
              >
                ×
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button class="btn" type="button" onclick={addRow}>{t('note.addLine')} <kbd>Alt+L</kbd></button>

    <p class="total">{t('note.total')}: <strong class="num">{formatMoney(total)}</strong></p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>
        {t('legend.cancel')} <kbd>Esc</kbd>
      </button>
      <button class="btn btn-primary" type="button" disabled={busy} onclick={() => void save()}>
        {t('note.save')} <kbd>Alt+S</kbd>
      </button>
    </div>
  </div>
</Modal>
