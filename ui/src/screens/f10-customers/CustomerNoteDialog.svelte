<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type {
    ArOpenItem,
    CustomerNote,
    CustomerNoteKind,
    CustomerNoteLineInput,
    GlAccount,
  } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';

  interface Props {
    customerId: number;
    /** The customer's open items: a credit note line can settle one of the open invoices. */
    openItems: ArOpenItem[];
    onclose: () => void;
    onposted: (note: CustomerNote) => void;
  }
  let { customerId, openItems, onclose, onposted }: Props = $props();

  interface Row {
    description: string;
    amount: number;
    /** The open item a credit note line settles, or `null` for an unallocated line. */
    debit_entry_id: number | null;
    /** The account the line posts to: a debit note line needs one, a credit note defaults. */
    gl_account_id: number | null;
  }

  function newRequestId(): string {
    const c = globalThis.crypto as Crypto | undefined;
    if (c && typeof c.randomUUID === 'function') return c.randomUUID();
    return `note-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
  }

  // One request id per dialog opening: a repeated Save after a lost reply cannot post twice.
  const requestId = newRequestId();
  let kind = $state<CustomerNoteKind>('CREDIT');
  let reason = $state('');
  let rows = $state<Row[]>([newRow()]);
  let accounts = $state.raw<GlAccount[]>([]);
  let error = $state('');
  let busy = $state(false);

  const invoices = $derived(openItems.filter((i) => i.open_amount > 0 && i.doc_type === 'INVOICE'));
  const total = $derived(rows.reduce((a, r) => a + r.amount, 0));

  function newRow(): Row {
    return { description: '', amount: 0, debit_entry_id: null, gl_account_id: null };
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
    if (reason.trim() === '') return t('note.reasonRequired');
    if (reason.trim().length > 200) return t('note.reasonTooLong');
    const lines = rows.filter((r) => r.description.trim() !== '' || r.amount > 0);
    if (lines.length === 0) return t('note.linesRequired');
    for (const r of lines) {
      if (r.description.trim() === '') return t('note.lineDescriptionRequired');
      if (!(r.amount > 0)) return t('note.lineAmountRequired');
      if (kind === 'DEBIT' && r.gl_account_id === null) return t('note.accountRequired');
    }
    return '';
  }

  async function save(): Promise<void> {
    if (busy || !inputsReady()) return;
    error = validate();
    if (error !== '') return;
    const lines: CustomerNoteLineInput[] = rows
      .filter((r) => r.description.trim() !== '' || r.amount > 0)
      .map((r) => {
        const line: CustomerNoteLineInput = { description: r.description.trim(), amount: r.amount };
        if (kind === 'CREDIT' && r.debit_entry_id !== null) line.debit_entry_id = r.debit_entry_id;
        if (r.gl_account_id !== null) line.gl_account_id = r.gl_account_id;
        return line;
      });
    busy = true;
    try {
      const res = await api.ar.note({
        client_request_id: requestId,
        kind,
        customer_id: customerId,
        reason: reason.trim(),
        lines,
      });
      onposted(res.note);
    } catch (e) {
      error = isApiError(e) ? e.message : t('note.failed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('note.title')}
  width={760}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'alt+s', handler: () => void save(), legend: 'legend.save' },
    { keys: 'alt+l', handler: addRow, legend: 'note.addLine' },
  ]}
>
  <div class="dialog">
    <h2>{t('note.title')}</h2>
    <div class="row">
      <label>
        <span class="th">{t('note.kind')}</span>
        <select class="input" bind:value={kind} aria-label={t('note.kind')}>
          <option value="CREDIT">{t('note.kindCredit')}</option>
          <option value="DEBIT">{t('note.kindDebit')}</option>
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
          {#if kind === 'CREDIT'}<th>{t('note.invoice')}</th>{/if}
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
                  {kind === 'CREDIT' ? t('note.accountDefault') : t('note.accountChoose')}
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
                  aria-label={t('note.invoice')}
                  value={row.debit_entry_id ?? ''}
                  onchange={(e) => {
                    const v = (e.currentTarget as HTMLSelectElement).value;
                    row.debit_entry_id = v === '' ? null : Number(v);
                  }}
                >
                  <option value="">{t('note.noInvoice')}</option>
                  {#each invoices as inv (inv.id)}
                    <option value={inv.id}>{inv.doc_no} · {formatMoney(inv.open_amount)}</option>
                  {/each}
                </select>
              </td>
            {/if}
            <td class="num">
              <MoneyInput
                label={t('note.amount')}
                value={row.amount}
                onchange={(v) => (row.amount = v)}
              />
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
