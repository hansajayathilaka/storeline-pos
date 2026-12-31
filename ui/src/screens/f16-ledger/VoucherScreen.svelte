<script lang="ts">
  // Manual vouchers: payment (PV-), receipt (RV-) and transfer (DEP-), one screen for the three kinds
  // (F16-FR-020..022). The form posts one balanced entry; the register below lists the vouchers of
  // this kind, with reversal (F16-BR-003) and the F19 print preview.
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { CashAccount, BankAccount, GlAccount } from '../../lib/api/types';
  import type { GlVoucher } from '../../lib/api/contract/vouchers';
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
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ledgerErrorKey } from './ledger.logic';
  import { voucherKeys } from './voucher.keys';
  import {
    canReverse,
    checkVoucher,
    emptyVoucherDraft,
    linesTotal,
    methodFor,
    methodsFor,
    postableAccounts,
    reversalReasonProblem,
    sideOptions,
    voucherRequest,
    type VoucherDraft,
    type VoucherKind,
  } from './voucher.logic';

  interface Props {
    kind: VoucherKind;
  }
  let { kind }: Props = $props();

  const today = todayColombo();
  const canVoucher = $derived(session.can('gl.voucher'));

  let accounts = $state.raw<GlAccount[]>([]);
  let cashAccounts = $state.raw<CashAccount[]>([]);
  let bankAccounts = $state.raw<BankAccount[]>([]);
  let register = $state.raw<GlVoucher[]>([]);
  let cursor = $state(0);
  let lineCursor = $state(0);
  let error = $state('');
  let notice = $state('');
  let preview = $state.raw<PrintPreviewResult | null>(null);

  let draft = $state<VoucherDraft>(
    emptyVoucherDraft(
      untrack(() => kind),
      today,
    ),
  );
  const ids = new RequestIds();

  let reverseTarget = $state<GlVoucher | null>(null);
  let reverseReason = $state('');
  let reverseError = $state('');

  const lineAccounts = $derived(postableAccounts(accounts));
  const sides = $derived(sideOptions(cashAccounts, bankAccounts));
  const methods = $derived(methodsFor(kind, draft.side));
  const selected = $derived(register[cursor] ?? null);
  const titleKey = $derived(
    kind === 'PAYMENT'
      ? 'voucher.payment.title'
      : kind === 'RECEIPT'
        ? 'voucher.receipt.title'
        : 'voucher.transfer.title',
  );

  onMount(() => {
    void loadRefs();
    void load();
  });

  async function loadRefs(): Promise<void> {
    const [accts, cash, bank] = await Promise.allSettled([
      api.gl.accounts({ include_inactive: false }),
      api.cashAccounts.list({ include_inactive: false }),
      api.bankAccounts.list({ include_inactive: false }),
    ]);
    accounts = accts.status === 'fulfilled' ? accts.value.accounts : [];
    cashAccounts = cash.status === 'fulfilled' ? cash.value : [];
    bankAccounts = bank.status === 'fulfilled' ? bank.value : [];
  }

  async function load(): Promise<void> {
    try {
      const res = await api.vouchers.list({ kind, limit: 50 });
      register = res.vouchers;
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
    draft = emptyVoucherDraft(kind, today);
    ids.done('post');
    error = '';
    notice = '';
  }

  /** The draft's problems are shown before any round trip; the backend still has the last word. */
  async function post(): Promise<void> {
    if (!canVoucher || !inputsReady()) return;
    error = '';
    notice = '';
    const problem = checkVoucher(draft);
    if (problem) {
      error = t(problem);
      return;
    }
    const body = voucherRequest(draft, '');
    try {
      const posted = await ids.send('post', body, (id) =>
        api.vouchers.post({ ...body, client_request_id: id }),
      );
      draft = emptyVoucherDraft(kind, today);
      notice = t('voucher.posted', { number: posted.number });
      toasts.show(t('voucher.posted', { number: posted.number }));
      await load();
    } catch (e) {
      error = failure(e);
    }
  }

  function openReverse(): void {
    const row = selected;
    if (!row || !canVoucher || !canReverse(row.status)) return;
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
      await api.vouchers.reverse({
        id: row.id,
        reason: reverseReason.trim(),
        business_date: today,
      });
      reverseTarget = null;
      notice = t('voucher.reversed', { number: row.number });
      await load();
    } catch (e) {
      reverseError = failure(e);
    }
  }

  /** F19: sends the selected voucher to the printer (each print is logged). */
  async function printVoucher(): Promise<PrintPreviewResult> {
    const row = selected;
    if (!row) throw new Error('no voucher selected');
    return api.gl.printVoucher({ voucher_id: row.id });
  }

  /** The same voucher on screen only: nothing is printed or counted. */
  async function previewVoucher(printKind?: PrintKind): Promise<PrintPreviewResult> {
    const row = selected;
    if (!row) throw new Error('no voucher selected');
    return api.sales.preview({ doc_type: 'GL_VOUCHER', doc_id: row.id, kind: printKind });
  }

  async function openPreview(): Promise<void> {
    if (!selected) return;
    error = '';
    try {
      preview = await previewVoucher();
    } catch (e) {
      error = failure(e);
    }
  }

  function addLine(): void {
    if (!canVoucher || kind === 'TRANSFER') return;
    draft.lines = [...draft.lines, { accountId: '', description: '', amount: null }];
    lineCursor = draft.lines.length - 1;
  }

  function removeLine(): void {
    if (!canVoucher || kind === 'TRANSFER' || draft.lines.length <= 1) return;
    draft.lines = draft.lines.filter((_, i) => i !== lineCursor);
    lineCursor = Math.max(0, Math.min(lineCursor, draft.lines.length - 1));
  }

  function onSideChange(): void {
    draft.method = methodFor(kind, draft.side, draft.method);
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

  /** The register's party column: the payee or payer; a transfer has none, so its narration shows. */
  function sideLabel(v: GlVoucher): string {
    return v.kind === 'TRANSFER' ? v.narration : (v.payee ?? '');
  }
</script>

<section class="page">
  <header class="head">
    <h1>{t(titleKey)}</h1>
    <div class="actions">
      <button class="btn" onclick={clearForm}>{t('legend.new')} <kbd>F6</kbd></button>
      <button class="btn primary" disabled={!canVoucher} onclick={() => void post()}>
        {t('legend.post')} <kbd>F7</kbd>
      </button>
      <button
        class="btn"
        disabled={!canVoucher || !selected || !canReverse(selected.status)}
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
  {#if !canVoucher}<p class="hint">{t('voucher.readOnly')}</p>{/if}

  <div class="form-grid">
    <DateInput
      label={t('voucher.date')}
      value={draft.date}
      businessDate={today}
      disabled={!canVoucher}
      onchange={(v) => (draft.date = v)}
    />
    <label>
      {kind === 'PAYMENT'
        ? t('voucher.paidFrom')
        : kind === 'RECEIPT'
          ? t('voucher.receivedInto')
          : t('voucher.transfer.from')}
      <select
        bind:value={draft.side}
        disabled={!canVoucher}
        onchange={onSideChange}
        data-testid="voucher-side"
      >
        <option value="">{t('voucher.pickAccount')}</option>
        {#each sides as s (s.value)}
          <option value={s.value}>{s.label}</option>
        {/each}
      </select>
    </label>
    {#if kind === 'TRANSFER'}
      <label>
        {t('voucher.transfer.to')}
        <select bind:value={draft.toSide} disabled={!canVoucher} data-testid="voucher-to-side">
          <option value="">{t('voucher.pickAccount')}</option>
          {#each sides as s (s.value)}
            <option value={s.value}>{s.label}</option>
          {/each}
        </select>
      </label>
      <MoneyInput
        label={t('voucher.amount')}
        value={draft.amount}
        onchange={(v) => (draft.amount = v)}
      />
    {:else}
      <label>
        {t('voucher.method')}
        <select bind:value={draft.method} disabled={!canVoucher} data-testid="voucher-method">
          {#each methods as m (m)}
            <option value={m}>{t(`voucher.method.${m.toLowerCase()}`)}</option>
          {/each}
        </select>
      </label>
      <label>
        {kind === 'PAYMENT' ? t('voucher.payee') : t('voucher.payer')}
        <input
          bind:value={draft.party}
          maxlength="80"
          disabled={!canVoucher}
          data-testid="voucher-party"
        />
      </label>
    {/if}
    <label class="wide">
      {t('voucher.narration')}
      <input bind:value={draft.narration} maxlength="200" disabled={!canVoucher} />
    </label>
  </div>

  {#if kind !== 'TRANSFER'}
    <table class="lines" aria-label={t('voucher.lines')}>
      <thead>
        <tr>
          <th>{t('voucher.line.account')}</th>
          <th>{t('voucher.line.description')}</th>
          <th class="num">{t('voucher.line.amount')}</th>
        </tr>
      </thead>
      <tbody>
        {#each draft.lines as line, i (i)}
          <tr class:selected={i === lineCursor} onclick={() => (lineCursor = i)}>
            <td>
              <select
                bind:value={line.accountId}
                disabled={!canVoucher}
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
                disabled={!canVoucher}
                aria-label={t('voucher.line.description')}
              />
            </td>
            <td class="num">
              <MoneyInput
                label={t('voucher.line.amount')}
                value={line.amount}
                onchange={(v) => (line.amount = v)}
              />
            </td>
          </tr>
        {/each}
      </tbody>
      <tfoot>
        <tr>
          <td colspan="2">
            <button class="btn" disabled={!canVoucher} onclick={addLine}>
              {t('voucher.line.add')} <kbd>F3</kbd>
            </button>
            <button
              class="btn"
              disabled={!canVoucher || draft.lines.length <= 1}
              onclick={removeLine}
            >
              {t('voucher.line.remove')} <kbd>F4</kbd>
            </button>
          </td>
          <td class="num" data-testid="voucher-total">{formatMoney(linesTotal(draft.lines))}</td>
        </tr>
      </tfoot>
    </table>
  {/if}

  <h2>{t('voucher.register')}</h2>
  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('voucher.col.number')}</th>
          <th>{t('voucher.col.date')}</th>
          <th>{t('voucher.col.party')}</th>
          <th>{t('voucher.col.method')}</th>
          <th class="num">{t('voucher.col.total')}</th>
          <th>{t('voucher.col.status')}</th>
        </tr>
      </thead>
      <tbody>
        {#each register as row, i (row.id)}
          <tr class:selected={i === cursor} onclick={() => (cursor = i)}>
            <td class="mono">{row.number}</td>
            <td>{formatDate(row.business_date)}</td>
            <td>{sideLabel(row)}</td>
            <td>{row.method ? t(`voucher.method.${row.method.toLowerCase()}`) : ''}</td>
            <td class="num">{formatMoney(row.total)}</td>
            <td>
              {row.status === 'POSTED' ? t('voucher.status.posted') : t('voucher.status.reversed')}
            </td>
          </tr>
        {:else}
          <tr><td colspan="6" class="empty">{t('voucher.register.empty')}</td></tr>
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
    onprint={printVoucher}
    onpreview={previewVoucher}
    onclose={() => (preview = null)}
  />
{/if}

{#if reverseTarget}
  <Modal label={t('voucher.reverseTitle')} width={480} onbackdrop={() => (reverseTarget = null)}>
    <div class="form">
      <ErrorPanel message={reverseError} />
      <p>{reverseTarget.number} · {formatMoney(reverseTarget.total)}</p>
      <label>
        {t('voucher.reverseReason')}
        <input bind:value={reverseReason} maxlength="200" data-testid="voucher-reverse-reason" />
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
