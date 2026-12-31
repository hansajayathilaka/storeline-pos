<script lang="ts">
  // The general journal (F16-FR-023): free balanced lines on non-control accounts (F16-BR-002),
  // posted as one manual entry (JV-). The register lists the manual journals (source JOURNAL); a
  // posted journal reverses with a reason (F16-BR-003) and prints through F19.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { GlAccount } from '../../lib/api/types';
  import type { JournalEntry } from '../../lib/api/contract/vouchers';
  import type { PrintKind, PrintPreviewResult } from '../../lib/api/contract/documents';
  import { isApiError } from '../../lib/api/transport';
  import { formatDate, formatMoney, todayColombo } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ledgerErrorKey } from './ledger.logic';
  import { voucherKeys } from './voucher.keys';
  import {
    blankJournalLine,
    canReverse,
    autoReverseKey,
    checkJournal,
    emptyJournalDraft,
    journalRequest,
    journalTotals,
    postableAccounts,
    reversalReasonProblem,
    type JournalDraft,
    type PartyType,
  } from './voucher.logic';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const today = todayColombo();
  const canJournal = $derived(session.can('gl.journal'));

  let accounts = $state.raw<GlAccount[]>([]);
  let register = $state.raw<JournalEntry[]>([]);
  let cursor = $state(0);
  let lineCursor = $state(0);
  let error = $state('');
  let notice = $state('');
  let preview = $state.raw<PrintPreviewResult | null>(null);

  let draft = $state<JournalDraft>(emptyJournalDraft(today));
  const ids = new RequestIds();

  let reverseTarget = $state<JournalEntry | null>(null);
  let reverseReason = $state('');
  let reverseError = $state('');

  const lineAccounts = $derived(postableAccounts(accounts));
  const totals = $derived(journalTotals(draft.lines));
  const selected = $derived(register[cursor] ?? null);

  onMount(() => {
    void loadAccounts();
    void startUp();
  });

  /** Automatic reversals due by today are posted first, then the register is read (F16-FR-023). */
  async function startUp(): Promise<void> {
    if (canJournal) {
      try {
        const res = await api.journals.runReversals();
        if (res.reversed > 0) notice = t('journal.autoReversed', { count: res.reversed });
      } catch (e) {
        error = failure(e);
      }
    }
    await load();
  }

  async function loadAccounts(): Promise<void> {
    try {
      accounts = (await api.gl.accounts({ include_inactive: false })).accounts;
    } catch (e) {
      accounts = [];
      error = failure(e);
    }
  }

  async function load(): Promise<void> {
    try {
      const res = await api.journals.register({ source_type: 'JOURNAL', limit: 50 });
      register = res.entries;
      cursor = Math.min(cursor, Math.max(0, register.length - 1));
    } catch (e) {
      error = failure(e);
    }
  }

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('voucher.error.generic');
  }

  function clearForm(): void {
    draft = emptyJournalDraft(today);
    ids.done('post');
    error = '';
    notice = '';
  }

  async function post(): Promise<void> {
    if (!canJournal || !inputsReady()) return;
    error = '';
    notice = '';
    const problem = checkJournal(draft);
    if (problem) {
      error = t(problem);
      return;
    }
    const body = journalRequest(draft, '');
    try {
      const posted = await ids.send('post', body, (id) =>
        api.journals.post({ ...body, client_request_id: id }),
      );
      draft = emptyJournalDraft(today);
      notice = t('journal.posted', { number: posted.number });
      toasts.show(t('journal.posted', { number: posted.number }));
      await load();
    } catch (e) {
      error = failure(e);
    }
  }

  function openReverse(): void {
    const row = selected;
    if (!row || !canJournal || !canReverse(row.status)) return;
    reverseTarget = row;
    reverseReason = '';
    reverseError = '';
  }

  async function confirmReverse(): Promise<void> {
    const row = reverseTarget;
    if (!row) return;
    const problem = reversalReasonProblem(reverseReason);
    if (problem) {
      reverseError = t(problem);
      return;
    }
    try {
      await api.journals.reverse({
        entry_id: row.id,
        reason: reverseReason.trim(),
        business_date: today,
      });
      reverseTarget = null;
      notice = t('journal.reversed', { number: row.number });
      await load();
    } catch (e) {
      reverseError = failure(e);
    }
  }

  async function printJournal(): Promise<PrintPreviewResult> {
    const row = selected;
    if (!row) throw new Error('no journal selected');
    return api.gl.printJournal({ entry_id: row.id });
  }

  /** The same journal on screen only: nothing is printed or counted. */
  async function previewJournal(printKind?: PrintKind): Promise<PrintPreviewResult> {
    const row = selected;
    if (!row) throw new Error('no journal selected');
    return api.sales.preview({ doc_type: 'GL_JOURNAL', doc_id: row.id, kind: printKind });
  }

  async function openPreview(): Promise<void> {
    if (!selected) return;
    error = '';
    try {
      preview = await previewJournal();
    } catch (e) {
      error = failure(e);
    }
  }

  function addLine(): void {
    if (!canJournal) return;
    draft.lines = [...draft.lines, blankJournalLine()];
    lineCursor = draft.lines.length - 1;
  }

  function removeLine(): void {
    if (!canJournal || draft.lines.length <= 2) return;
    draft.lines = draft.lines.filter((_, i) => i !== lineCursor);
    lineCursor = Math.max(0, Math.min(lineCursor, draft.lines.length - 1));
  }

  /** A party tag needs a party type; clearing the type clears the id. */
  function setPartyType(line: JournalDraft['lines'][number], value: PartyType): void {
    line.partyType = value;
    if (value === '') line.partyId = '';
  }

  $effect(() =>
    keys.mount(
      'screen',
      voucherKeys({
        moveRegister: (d) => (cursor = Math.max(0, Math.min(register.length - 1, cursor + d))),
        newVoucher: clearForm,
        addLine,
        removeLine,
        post: () => void post(),
        reverse: openReverse,
        print: () => void openPreview(),
      }),
    ),
  );

  $effect(() =>
    keys.mount(
      'dialog',
      reverseTarget
        ? [
            {
              keys: 'escape',
              handler: () => ((reverseTarget = null), true),
              legend: 'legend.close',
            },
            { keys: 'f2', handler: () => (void confirmReverse(), true), legend: 'legend.save' },
          ]
        : [],
    ),
  );
</script>

<section class="page">
  <header class="head">
    <h1>{t('journal.title')}</h1>
    <div class="actions">
      <button class="btn" onclick={clearForm}>{t('legend.new')} <kbd>F6</kbd></button>
      <button class="btn primary" disabled={!canJournal} onclick={() => void post()}>
        {t('legend.post')} <kbd>F7</kbd>
      </button>
      <button
        class="btn"
        disabled={!canJournal || !selected || !canReverse(selected.status)}
        onclick={openReverse}
      >
        {t('voucher.legend.reverse')} <kbd>F8</kbd>
      </button>
      <button class="btn" disabled={!selected} onclick={() => void openPreview()}>
        {t('legend.print')} <kbd>F9</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={error} />
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if !canJournal}<p class="hint">{t('journal.readOnly')}</p>{/if}

  <div class="form-grid">
    <DateInput
      label={t('voucher.date')}
      value={draft.date}
      businessDate={today}
      disabled={!canJournal}
      onchange={(v) => (draft.date = v)}
    />
    <label class="wide">
      {t('voucher.narration')}
      <input
        bind:value={draft.narration}
        maxlength="200"
        disabled={!canJournal}
        data-testid="journal-narration"
      />
    </label>
    <label class="check">
      <input
        type="checkbox"
        bind:checked={draft.autoReverse}
        disabled={!canJournal}
        data-testid="journal-auto-reverse"
      />
      {t('journal.autoReverse')}
    </label>
    {#if draft.autoReverse}
      <DateInput
        label={t('journal.autoReverse.date')}
        value={draft.reversalDate}
        businessDate={today}
        disabled={!canJournal}
        onchange={(v) => (draft.reversalDate = v)}
      />
      <p class="hint wide">{t('journal.autoReverse.hint')}</p>
    {/if}
  </div>

  <table class="lines" aria-label={t('journal.lines')}>
    <thead>
      <tr>
        <th>{t('voucher.line.account')}</th>
        <th>{t('voucher.line.description')}</th>
        <th class="num">{t('journal.line.debit')}</th>
        <th class="num">{t('journal.line.credit')}</th>
        <th>{t('journal.line.party')}</th>
        <th>{t('journal.line.partyId')}</th>
      </tr>
    </thead>
    <tbody>
      {#each draft.lines as line, i (i)}
        <tr class:selected={i === lineCursor} onclick={() => (lineCursor = i)}>
          <td>
            <select
              bind:value={line.accountId}
              disabled={!canJournal}
              aria-label={t('voucher.line.account')}
            >
              <option value="">{t('voucher.pickAccount')}</option>
              {#each lineAccounts as a (a.id)}
                <option value={a.id}>{a.code} {a.name}</option>
              {/each}
            </select>
          </td>
          <td>
            <input
              bind:value={line.description}
              maxlength="120"
              disabled={!canJournal}
              aria-label={t('voucher.line.description')}
            />
          </td>
          <td class="num">
            <MoneyInput
              label={t('journal.line.debit')}
              value={line.debit}
              onchange={(v) => (line.debit = v)}
            />
          </td>
          <td class="num">
            <MoneyInput
              label={t('journal.line.credit')}
              value={line.credit}
              onchange={(v) => (line.credit = v)}
            />
          </td>
          <td>
            <select
              value={line.partyType}
              disabled={!canJournal}
              aria-label={t('journal.line.party')}
              onchange={(e) =>
                setPartyType(line, (e.currentTarget as HTMLSelectElement).value as PartyType)}
            >
              <option value="">{t('journal.party.none')}</option>
              <option value="CUSTOMER">{t('journal.party.customer')}</option>
              <option value="SUPPLIER">{t('journal.party.supplier')}</option>
              {#if moduleOn('mechanics') || line.partyType === 'MECHANIC'}<option value="MECHANIC">
                  {t('journal.party.mechanic')}
                </option>{/if}
            </select>
          </td>
          <td>
            <input
              inputmode="numeric"
              bind:value={line.partyId}
              disabled={!canJournal || line.partyType === ''}
              aria-label={t('journal.line.partyId')}
            />
          </td>
        </tr>
      {/each}
    </tbody>
    <tfoot>
      <tr>
        <td colspan="2">
          <button class="btn" disabled={!canJournal} onclick={addLine}>
            {t('voucher.line.add')} <kbd>F3</kbd>
          </button>
          <button
            class="btn"
            disabled={!canJournal || draft.lines.length <= 2}
            onclick={removeLine}
          >
            {t('voucher.line.remove')} <kbd>F4</kbd>
          </button>
        </td>
        <td class="num" data-testid="journal-debit">{formatMoney(totals.debit)}</td>
        <td class="num" data-testid="journal-credit">{formatMoney(totals.credit)}</td>
        <td colspan="2" data-testid="journal-balance">
          {totals.balanced
            ? t('journal.balanced')
            : t('journal.notBalanced', { amount: formatMoney(totals.difference) })}
        </td>
      </tr>
    </tfoot>
  </table>

  <h2>{t('journal.register')}</h2>
  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('journal.col.number')}</th>
          <th>{t('voucher.col.date')}</th>
          <th>{t('voucher.narration')}</th>
          <th class="num">{t('voucher.col.total')}</th>
          <th>{t('voucher.col.status')}</th>
          <th>{t('journal.col.autoReverse')}</th>
        </tr>
      </thead>
      <tbody>
        {#each register as row, i (row.id)}
          <tr class:selected={i === cursor} onclick={() => (cursor = i)}>
            <td class="mono">{row.number}</td>
            <td>{formatDate(row.business_date)}</td>
            <td>{row.narration}</td>
            <td class="num">{formatMoney(row.total)}</td>
            <td>
              {row.status === 'POSTED' ? t('voucher.status.posted') : t('voucher.status.reversed')}
            </td>
            <td data-testid="journal-auto-status">
              {#if row.scheduled_reversal}
                {t(autoReverseKey(row.scheduled_reversal.status), {
                  date: formatDate(row.scheduled_reversal.reversal_date),
                })}
              {/if}
            </td>
          </tr>
        {:else}
          <tr><td colspan="6" class="empty">{t('journal.register.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="hint">
    <kbd>Alt+↑↓</kbd>
    {t('voucher.hint.register')} · <kbd>F8</kbd>
    {t('voucher.legend.reverse')} ·
    <kbd>F9</kbd>
    {t('legend.print')}
  </p>
</section>

{#if preview}
  <PrintPreview
    {preview}
    onprint={printJournal}
    onpreview={previewJournal}
    onclose={() => (preview = null)}
  />
{/if}

{#if reverseTarget}
  <Modal label={t('journal.reverseTitle')} width={480} onbackdrop={() => (reverseTarget = null)}>
    <div class="form">
      <ErrorPanel message={reverseError} />
      <p>{reverseTarget.number} · {formatMoney(reverseTarget.total)}</p>
      <label>
        {t('voucher.reverseReason')}
        <input bind:value={reverseReason} maxlength="200" data-testid="journal-reverse-reason" />
      </label>
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (reverseTarget = null)}>{t('legend.close')}</button>
      <button class="btn primary" onclick={() => void confirmReverse()}>
        {t('voucher.reverseConfirm')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{/if}
