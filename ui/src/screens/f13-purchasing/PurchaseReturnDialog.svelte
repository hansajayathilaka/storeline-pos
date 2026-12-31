<script lang="ts">
  // F13-FR-020: goods go back to the supplier against a posted GRN. The backend makes the draft, limits
  // each line to what can still be returned, takes the stock out and reduces what the shop owes.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { ApiFault, isApiError } from '../../lib/api/transport';
  import type { PurchaseReturnPostRequest } from '../../lib/api/generated/PurchaseReturnPostRequest';
  import type { PurchaseReturnDetail } from '../../lib/api/generated/PurchaseReturnDetail';
  import type { RefundType } from '../../lib/api/generated/RefundType';
  import type { Grn, Warning } from '../../lib/api/types';
  import ApprovalDialog from '../../lib/components/ApprovalDialog.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { inputsReady } from '../../lib/components/inputGuard';
  import Modal from '../../lib/components/Modal.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';
  import WarningBanner from '../../lib/components/WarningBanner.svelte';
  import { formatQty } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { newRequestId } from '../../lib/util/requestId';
  import { returnLines } from './purchaseReturn';

  interface Props {
    grn: Grn;
    onclose: () => void;
    onposted: (posted: PurchaseReturnDetail) => void;
  }
  let { grn, onclose, onposted }: Props = $props();

  // One id for the draft and one for the post: a repeated F5 continues the same return.
  const draftId = newRequestId();
  const postId = newRequestId();
  let qty = $state<Record<number, number>>({});
  let reason = $state('');
  let refund = $state<RefundType>(
    untrack(() => (grn.payment_type === 'CASH' ? 'CASH' : 'PAYABLE')),
  );
  let warnings = $state.raw<Warning[]>([]);
  let error = $state('');
  let busy = $state(false);

  const wanted = $derived(
    grn.lines
      .map((l) => ({ item_id: l.item_id, item_code: l.item_code, qty: qty[l.line_no] ?? 0 }))
      .filter((l) => l.qty > 0),
  );

  /** What the user has filled in, to see whether it changed since a post without an answer. */
  const filledIn = $derived(JSON.stringify([wanted, reason.trim(), refund]));
  /** A post whose answer never came: the return may be posted already. */
  let unanswered = $state.raw<{ request: PurchaseReturnPostRequest; filledIn: string } | null>(
    null,
  );
  /** Stock policy BLOCK: the return a supervisor must approve first (F05-BR-005). */
  let approvalFor = $state<number | null>(null);

  /** One post. No answer (or an answer that cannot be read) leaves it open whether it was posted. */
  async function send(request: PurchaseReturnPostRequest, given: string): Promise<void> {
    try {
      const res = await api.direct('purchase_return_post', request);
      unanswered = null;
      onposted(res.purchase_return);
    } catch (e) {
      if (isApiError(e) && e.code !== 'INTERNAL') {
        // A refusal is an answer: nothing was posted.
        unanswered = null;
        if (e.code === 'APPROVAL_REQUIRED' && request.approval_token === null) {
          warnings = [];
          approvalFor = request.return_id;
          return;
        }
        throw e;
      }
      unanswered = { request, filledIn: given };
      warnings = [];
      error = t('grnDoc.return.noAnswer');
    }
  }

  async function post(acknowledged: string[] = [], token: string | null = null): Promise<void> {
    if (busy || !inputsReady()) return;
    error = '';
    if (unanswered) {
      // Only the same post again: its request id gives back the first result. The draft steps would be
      // refused on a posted return, and other quantities could take the goods out a second time.
      if (unanswered.filledIn !== filledIn) {
        error = t('grnDoc.return.changedAfterPost');
        return;
      }
      busy = true;
      try {
        await send(unanswered.request, unanswered.filledIn);
      } catch (e) {
        showRefusal(e);
      } finally {
        busy = false;
      }
      return;
    }
    if (wanted.length === 0) {
      error = t('grnDoc.return.noLines');
      return;
    }
    if (reason.trim() === '') {
      error = t('form.required', { field: t('form.reason') });
      return;
    }
    busy = true;
    const given = filledIn;
    try {
      const draft = await api.direct('purchase_return_from_grn', {
        client_request_id: draftId,
        grn_id: grn.id,
      });
      const lines = returnLines(wanted, draft.lines);
      if (!lines.ok) {
        throw new ApiFault({
          code: 'VALIDATION',
          message: t('grnDoc.return.tooMany', {
            item: lines.item_code,
            qty: formatQty(lines.returnable),
          }),
        });
      }
      await api.direct('purchase_return_save_draft', {
        return_id: draft.id,
        reason: reason.trim(),
        refund_type: refund,
        lines: lines.lines,
      });
      await send(
        {
          client_request_id: postId,
          return_id: draft.id,
          acknowledged_warnings: acknowledged,
          approval_token: token,
        },
        given,
      );
    } catch (e) {
      showRefusal(e);
    } finally {
      busy = false;
    }
  }

  function showRefusal(e: unknown): void {
    const found = isApiError(e) ? e.details?.warnings : undefined;
    if (Array.isArray(found) && found.length > 0) warnings = found as Warning[];
    else {
      warnings = [];
      error = isApiError(e) ? e.message : t('form.failed');
    }
  }

  function accept(): void {
    if (warnings.length > 0) void post(warnings.map((w) => w.key));
  }
</script>

<Modal
  label={t('grnDoc.return.title')}
  width={760}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'f5', handler: () => void post(), legend: 'legend.post' },
    { keys: 'ctrl+enter', handler: accept, when: () => warnings.length > 0, allowInInput: true },
  ]}
>
  <div class="box">
    <h2>{t('grnDoc.return.title')} · <span class="mono">{grn.number}</span></h2>
    <ErrorPanel message={error} />
    <WarningBanner {warnings} onacknowledge={accept} />
    <div class="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t('card.itemCode')}</th>
            <th>{t('card.description')}</th>
            <th class="num">{t('grnDoc.return.received')}</th>
            <th class="num">{t('grnDoc.return.qty')}</th>
          </tr>
        </thead>
        <tbody>
          {#each grn.lines as line (line.line_no)}
            <tr>
              <td class="mono">{line.item_code}</td>
              <td>{line.description}</td>
              <td class="num">{formatQty(line.qty)}</td>
              <td class="qty">
                <QtyInput
                  label={`${t('grnDoc.return.qty')} ${line.item_code}`}
                  value={qty[line.line_no] ?? 0}
                  onchange={(v) => {
                    qty[line.line_no] = v;
                    warnings = [];
                  }}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="row">
      <label class="grow">
        <span class="th">{t('form.reason')} *</span>
        <input class="input" maxlength="200" bind:value={reason} />
      </label>
      <label>
        <span class="th">{t('grnDoc.return.refund')}</span>
        <select class="input" bind:value={refund}>
          <option value="PAYABLE">{t('grnDoc.return.PAYABLE')}</option>
          <option value="CASH">{t('grnDoc.return.CASH')}</option>
        </select>
      </label>
    </div>
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button class="btn btn-primary" type="button" disabled={busy} onclick={() => void post()}>
        {busy ? t('common.wait') : t('grnDoc.return.post')} <kbd>F5</kbd>
      </button>
    </div>
  </div>
</Modal>

{#if approvalFor !== null}
  <ApprovalDialog
    action="stock.adjust.approve"
    actionLabel={t('grnDoc.return.approve')}
    entityType="purchase_return"
    entityId={approvalFor}
    onapproved={(token) => {
      approvalFor = null;
      void post([], token);
    }}
    onclose={() => (approvalFor = null)}
  />
{/if}

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 16px;
  }
  h2 {
    margin: 0;
  }
  .tablewrap {
    overflow: auto;
  }
  .qty {
    width: 130px;
  }
  .row {
    display: flex;
    gap: 12px;
  }
  .grow {
    flex: 1;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
