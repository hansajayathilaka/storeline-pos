<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { BankAccount, CashAccount, GlAccount } from '../../lib/api/types';
  import type { RecurringInstance, RecurringTemplate } from '../../lib/api/contract/recurring';
  import type { PrintKind, PrintPreviewResult } from '../../lib/api/contract/documents';
  import { isApiError } from '../../lib/api/transport';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ledgerErrorKey } from './ledger.logic';
  import { recurringKeys } from './recurring.keys';
  import {
    canDecide,
    checkForm,
    emptyForm,
    formFrom,
    linesTotal,
    skipReason,
    statusKey,
    toInput,
    type TemplateForm,
  } from './recurring.logic';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();

  const canManage = $derived(session.can('gl.accounts.manage'));
  const canVoucher = $derived(session.can('gl.voucher'));

  let templates = $state.raw<RecurringTemplate[]>([]);
  let dues = $state.raw<RecurringInstance[]>([]);
  let accounts = $state.raw<GlAccount[]>([]);
  let cashAccounts = $state.raw<CashAccount[]>([]);
  let bankAccounts = $state.raw<BankAccount[]>([]);
  let tCursor = $state(0);
  let dCursor = $state(0);
  let statusFilter = $state<'' | 'DRAFT' | 'POSTED' | 'SKIPPED'>('DRAFT');
  let error = $state('');
  let notice = $state('');
  let preview = $state.raw<PrintPreviewResult | null>(null);

  type Dialog =
    | { mode: 'template'; editing: RecurringTemplate | null }
    | { mode: 'skip'; due: RecurringInstance };
  let dialog = $state<Dialog | null>(null);
  let dialogError = $state('');
  let form = $state<TemplateForm>(emptyForm('2026-01'));
  let skipText = $state('');

  const selectedTemplate = $derived(templates[tCursor] ?? null);
  const selectedDue = $derived(dues[dCursor] ?? null);
  /** Accounts a line can post to: active, manual, not control (F16-BR-002). */
  const lineAccounts = $derived(
    accounts.filter((a) => a.allow_manual && !a.is_control && a.is_active),
  );
  const payAccounts = $derived(
    form.method === 'CASH'
      ? cashAccounts.map((c) => ({ id: c.id, label: c.name }))
      : bankAccounts.map((b) => ({ id: b.id, label: b.name })),
  );

  onMount(() => {
    form = emptyForm(currentPeriod());
    void load();
    void api.gl.accounts({}).then(
      (res) => (accounts = res.accounts),
      () => (accounts = []),
    );
    void api.cashAccounts.list({ include_inactive: false }).then(
      (list) => (cashAccounts = list),
      () => (cashAccounts = []),
    );
    void api.bankAccounts.list({ include_inactive: false }).then(
      (list) => (bankAccounts = list),
      () => (bankAccounts = []),
    );
  });

  function currentPeriod(): string {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
  }

  function failure(e: unknown): string {
    const key = ledgerErrorKey(e);
    if (key) return t(key);
    return isApiError(e) ? e.message : t('recurring.error.generic');
  }

  async function load(): Promise<void> {
    error = '';
    try {
      const [list, due] = await Promise.all([
        api.recurring.templates(),
        api.recurring.instances({ status: statusFilter === '' ? undefined : statusFilter }),
      ]);
      templates = list.templates;
      dues = due.instances;
      tCursor = Math.min(tCursor, Math.max(0, templates.length - 1));
      dCursor = Math.min(dCursor, Math.max(0, dues.length - 1));
    } catch (e) {
      error = failure(e);
    }
  }

  const ids = new RequestIds();

  /** Creates the drafts of every due month up to today (F16-BR-011). Repeating it adds nothing. */
  async function generate(): Promise<void> {
    if (!canVoucher) return;
    error = '';
    notice = '';
    try {
      const body = { as_of: todayYmd() };
      const res = await ids.send('generate', body, (id) =>
        api.recurring.generate({ client_request_id: id, ...body }),
      );
      notice = t('recurring.generated', { count: res.created });
      statusFilter = 'DRAFT';
      await load();
    } catch (e) {
      error = failure(e);
    }
  }

  function todayYmd(): string {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  }

  function openNew(): void {
    if (!canManage) return;
    form = emptyForm(currentPeriod());
    dialogError = '';
    dialog = { mode: 'template', editing: null };
  }

  function openEdit(): void {
    const row = selectedTemplate;
    if (!row || !canManage) return;
    form = formFrom(row);
    dialogError = '';
    dialog = { mode: 'template', editing: row };
  }

  async function saveTemplate(): Promise<void> {
    if (dialog?.mode !== 'template' || !inputsReady()) return;
    const problem = checkForm(form);
    if (problem) {
      dialogError = t(problem);
      return;
    }
    try {
      const editing = dialog.editing;
      if (editing) {
        await api.recurring.update({
          id: editing.id,
          row_version: editing.row_version,
          template: toInput(form),
        });
      } else {
        const body = { template: toInput(form) };
        await ids.send('create', body, (id) =>
          api.recurring.create({ client_request_id: id, ...body }),
        );
      }
      dialog = null;
      toasts.show(t('recurring.saved'));
      await load();
    } catch (e) {
      dialogError = failure(e);
    }
  }

  async function post(): Promise<void> {
    const due = selectedDue;
    if (!due || !canVoucher || !canDecide(due)) return;
    error = '';
    notice = '';
    try {
      const body = { instance_id: due.id };
      const posted = await ids.send(`post ${due.id}`, body, (id) =>
        api.recurring.post({ client_request_id: id, ...body }),
      );
      notice = t('recurring.posted', { number: posted.voucher_number ?? '' });
      await load();
    } catch (e) {
      error = failure(e);
    }
  }

  /** F19: sends the voucher of the selected posted month to the printer (each print is logged). */
  async function printVoucher(): Promise<PrintPreviewResult> {
    const due = selectedDue;
    if (!due?.gl_voucher_id) throw new Error('no posted voucher');
    return api.gl.printVoucher({ voucher_id: due.gl_voucher_id });
  }

  /** The same voucher on screen only: nothing is printed or counted. */
  async function previewVoucher(kind?: PrintKind): Promise<PrintPreviewResult> {
    const due = selectedDue;
    if (!due?.gl_voucher_id) throw new Error('no posted voucher');
    return api.sales.preview({ doc_type: 'GL_VOUCHER', doc_id: due.gl_voucher_id, kind });
  }

  async function openPreview(): Promise<void> {
    if (!selectedDue?.gl_voucher_id) return;
    error = '';
    try {
      preview = await previewVoucher();
    } catch (e) {
      error = failure(e);
    }
  }

  function openSkip(): void {
    const due = selectedDue;
    if (!due || !canVoucher || !canDecide(due)) return;
    skipText = '';
    dialogError = '';
    dialog = { mode: 'skip', due };
  }

  async function confirmSkip(): Promise<void> {
    if (dialog?.mode !== 'skip') return;
    const reason = skipReason(skipText);
    if (reason === null) {
      dialogError = t('recurring.error.reason');
      return;
    }
    try {
      const body = { instance_id: dialog.due.id, reason };
      await ids.send('skip', body, (id) => api.recurring.skip({ client_request_id: id, ...body }));
      dialog = null;
      toasts.show(t('recurring.skipped'));
      await load();
    } catch (e) {
      dialogError = failure(e);
    }
  }

  $effect(() =>
    keys.mount(
      'screen',
      recurringKeys({
        moveTemplate: (d) => (tCursor = Math.max(0, Math.min(templates.length - 1, tCursor + d))),
        moveDue: (d) => (dCursor = Math.max(0, Math.min(dues.length - 1, dCursor + d))),
        newTemplate: openNew,
        editTemplate: openEdit,
        generate: () => void generate(),
        post: () => void post(),
        skip: openSkip,
        print: () => void openPreview(),
      }),
    ),
  );

  $effect(() =>
    keys.mount(
      'dialog',
      dialog
        ? [
            { keys: 'escape', handler: () => ((dialog = null), true), legend: 'legend.close' },
            {
              keys: 'f2',
              handler: () => (
                void (dialog?.mode === 'skip' ? confirmSkip() : saveTemplate()),
                true
              ),
              legend: 'legend.save',
            },
          ]
        : [],
    ),
  );

  function lineDelete(index: number): void {
    form.lines = form.lines.filter((_, i) => i !== index);
  }

  function lineAdd(): void {
    form.lines = [...form.lines, { accountId: '', description: '', amount: null }];
  }
</script>

<section class="page">
  <header class="head">
    <h1>{t('recurring.title')}</h1>
    <div class="actions">
      <label>
        {t('recurring.filter.status')}
        <select bind:value={statusFilter} onchange={() => void load()}>
          <option value="DRAFT">{t('recurring.status.draft')}</option>
          <option value="POSTED">{t('recurring.status.posted')}</option>
          <option value="SKIPPED">{t('recurring.status.skipped')}</option>
          <option value="">{t('recurring.filter.all')}</option>
        </select>
      </label>
      <button class="btn" disabled={!canVoucher} onclick={() => void generate()}>
        {t('recurring.generate')} <kbd>F5</kbd>
      </button>
      <button class="btn" disabled={!canManage} onclick={openNew}>
        {t('recurring.new')} <kbd>F6</kbd>
      </button>
      <button class="btn" disabled={!canManage || !selectedTemplate} onclick={openEdit}>
        {t('recurring.edit')} <kbd>F4</kbd>
      </button>
    </div>
  </header>

  <ErrorPanel message={error} />
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}

  <h2>{t('recurring.templates')}</h2>
  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('recurring.col.code')}</th>
          <th>{t('recurring.col.name')}</th>
          <th>{t('recurring.col.kind')}</th>
          <th>{t('recurring.col.method')}</th>
          <th>{t('recurring.col.day')}</th>
          <th>{t('recurring.col.period')}</th>
          <th class="num">{t('recurring.col.total')}</th>
          <th>{t('recurring.col.active')}</th>
        </tr>
      </thead>
      <tbody>
        {#each templates as row, i (row.id)}
          <tr class:selected={i === tCursor} onclick={() => (tCursor = i)} ondblclick={openEdit}>
            <td class="mono">{row.code}</td>
            <td>{row.name}</td>
            <td>
              {row.kind === 'RECEIPT' ? t('recurring.kind.receipt') : t('recurring.kind.payment')}
            </td>
            <td>
              {row.method === 'CASH' ? t('recurring.method.cash') : t('recurring.method.bank')}
            </td>
            <td>{row.day_of_month}</td>
            <td>
              {row.start_period}{row.end_period ? ` – ${row.end_period}` : ''}
            </td>
            <td class="num">{formatMoney(row.total)}</td>
            <td>{row.is_active ? t('recurring.yes') : t('recurring.no')}</td>
          </tr>
        {:else}
          <tr><td colspan="8" class="empty">{t('recurring.templates.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>

  <h2>{t('recurring.due')}</h2>
  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('recurring.col.template')}</th>
          <th>{t('recurring.col.period')}</th>
          <th>{t('recurring.col.dueDate')}</th>
          <th class="num">{t('recurring.col.total')}</th>
          <th>{t('recurring.col.status')}</th>
          <th>{t('recurring.col.voucher')}</th>
          <th>{t('recurring.col.reason')}</th>
        </tr>
      </thead>
      <tbody>
        {#each dues as row, i (row.id)}
          <tr class:selected={i === dCursor} onclick={() => (dCursor = i)}>
            <td>{row.template_code} · {row.template_name}</td>
            <td>{row.period}</td>
            <td>{row.due_date}</td>
            <td class="num">{formatMoney(row.total)}</td>
            <td>{t(statusKey(row.status))}</td>
            <td class="mono">{row.voucher_number ?? ''}</td>
            <td>{row.skip_reason ?? ''}</td>
          </tr>
        {:else}
          <tr><td colspan="7" class="empty">{t('recurring.due.empty')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="hint">
    <kbd>↑↓</kbd>
    {t('recurring.hint.due')} · <kbd>Alt+↑↓</kbd>
    {t('recurring.hint.templates')} ·
    <kbd>F7</kbd>
    {t('legend.post')} · <kbd>F8</kbd>
    {t('legend.skip')} · <kbd>F9</kbd>
    {t('legend.print')}
  </p>
  {#if !canManage}<p class="hint">{t('recurring.readOnly')}</p>{/if}
</section>

{#if preview}
  <PrintPreview
    {preview}
    onprint={printVoucher}
    onpreview={previewVoucher}
    onclose={() => (preview = null)}
  />
{/if}

{#if dialog?.mode === 'template'}
  <Modal
    label={dialog.editing ? t('recurring.editTitle') : t('recurring.newTitle')}
    width={680}
    onbackdrop={() => (dialog = null)}
  >
    <div class="form">
      <ErrorPanel message={dialogError} />
      <label>
        {t('recurring.col.code')}
        <input bind:value={form.code} data-testid="recurring-code" maxlength="12" />
      </label>
      <label>
        {t('recurring.col.name')}
        <input bind:value={form.name} data-testid="recurring-name" maxlength="80" />
      </label>
      <label>
        {t('recurring.col.kind')}
        <select bind:value={form.kind}>
          <option value="PAYMENT">{t('recurring.kind.payment')}</option>
          <option value="RECEIPT">{t('recurring.kind.receipt')}</option>
        </select>
      </label>
      <label>
        {t('recurring.col.method')}
        <select bind:value={form.method} onchange={() => (form.accountId = '')}>
          <option value="BANK_TRANSFER">{t('recurring.method.bank')}</option>
          <option value="CASH">{t('recurring.method.cash')}</option>
        </select>
      </label>
      <label>
        {form.method === 'CASH' ? t('recurring.cashAccount') : t('recurring.bankAccount')}
        <select bind:value={form.accountId}>
          <option value="">{t('recurring.pickAccount')}</option>
          {#each payAccounts as a (a.id)}
            <option value={a.id}>{a.label}</option>
          {/each}
        </select>
      </label>
      <label>
        {t('recurring.payee')}
        <input bind:value={form.payee} maxlength="80" />
      </label>
      <label>
        {t('recurring.col.day')}
        <input type="number" min="1" max="28" bind:value={form.day} />
      </label>
      <label>
        {t('recurring.startPeriod')}
        <input bind:value={form.startPeriod} placeholder="YYYY-MM" />
      </label>
      <label>
        {t('recurring.endPeriod')}
        <input bind:value={form.endPeriod} placeholder="YYYY-MM" />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={form.active} />
        {t('recurring.col.active')}
      </label>

      <table class="lines" aria-label={t('recurring.lines')}>
        <thead>
          <tr>
            <th>{t('recurring.line.account')}</th>
            <th>{t('recurring.line.description')}</th>
            <th class="num">{t('recurring.line.amount')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each form.lines as line, i (i)}
            <tr>
              <td>
                <select bind:value={line.accountId} aria-label={t('recurring.line.account')}>
                  <option value="">{t('recurring.pickAccount')}</option>
                  {#each lineAccounts as a (a.id)}
                    <option value={a.id}>{a.code} {a.name}</option>
                  {/each}
                </select>
              </td>
              <td>
                <input
                  bind:value={line.description}
                  maxlength="120"
                  aria-label={t('recurring.line.description')}
                />
              </td>
              <td>
                <MoneyInput
                  label={t('recurring.line.amount')}
                  value={line.amount}
                  onchange={(v) => (line.amount = v)}
                />
              </td>
              <td>
                <button
                  class="btn"
                  onclick={() => lineDelete(i)}
                  aria-label={t('recurring.line.remove')}
                >
                  ✕
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
        <tfoot>
          <tr>
            <td colspan="2">
              <button class="btn" onclick={lineAdd}>{t('recurring.line.add')}</button>
            </td>
            <td class="num">{formatMoney(linesTotal(form.lines))}</td>
            <td></td>
          </tr>
        </tfoot>
      </table>
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (dialog = null)}>{t('legend.close')}</button>
      <button class="btn primary" onclick={() => void saveTemplate()}>
        {t('legend.save')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{:else if dialog?.mode === 'skip'}
  <Modal label={t('recurring.skipTitle')} width={480} onbackdrop={() => (dialog = null)}>
    <div class="form">
      <ErrorPanel message={dialogError} />
      <p>{dialog.due.template_name} · {dialog.due.period}</p>
      <label>
        {t('recurring.col.reason')}
        <input bind:value={skipText} maxlength="200" data-testid="recurring-skip-reason" />
      </label>
    </div>
    <footer class="form-actions">
      <button class="btn" onclick={() => (dialog = null)}>{t('legend.close')}</button>
      <button class="btn primary" onclick={() => void confirmSkip()}>
        {t('recurring.skipConfirm')} <kbd>F2</kbd>
      </button>
    </footer>
  </Modal>
{/if}
