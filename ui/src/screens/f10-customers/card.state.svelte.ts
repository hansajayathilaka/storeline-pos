import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  Customer,
  CustomerCard,
  CustomersUpdateRequest,
  ReceiptKind,
  ReceiptPostResult,
  ReceiptValidateResult,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

function newUuid(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `rc-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

export type ReceiptOutcome = { ok: true; result: ReceiptPostResult } | { ok: false; error: string };

/** Customer card, ledger and quick receipt (S19, F10-FR-004/012/020). */
export class CustomerCardState {
  card = $state.raw<CustomerCard | null>(null);
  loading = $state(true);
  busy = $state(false);
  error = $state('');

  constructor(
    private readonly customerId: number,
    private readonly saved: Record<string, unknown>,
  ) {
    if (typeof saved.receipt_request_id !== 'string') saved.receipt_request_id = newUuid();
  }

  private get requestId(): string {
    return typeof this.saved.receipt_request_id === 'string'
      ? this.saved.receipt_request_id
      : newUuid();
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.card = await api.customers.card(this.customerId);
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async update(req: CustomersUpdateRequest): Promise<string | null> {
    this.busy = true;
    this.error = '';
    try {
      await api.customers.update(req);
      await this.load();
      return null;
    } catch (e) {
      const message = isApiError(e) ? e.message : t('card.editFailed');
      this.error = message;
      return message;
    } finally {
      this.busy = false;
    }
  }

  async validateReceipt(amount: number): Promise<ReceiptValidateResult | null> {
    try {
      return await api.receipts.validate({ customer_id: this.customerId, amount });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async postReceipt(amount: number, kind: ReceiptKind, reference: string): Promise<ReceiptOutcome> {
    this.busy = true;
    this.error = '';
    try {
      const result = await api.receipts.post({
        customer_id: this.customerId,
        tenders: [{ kind, amount, reference: reference.trim() || undefined }],
        client_request_id: this.requestId,
      });
      this.saved.receipt_request_id = newUuid();
      await this.load();
      return { ok: true, result };
    } catch (e) {
      const message = isApiError(e) ? e.message : t('card.receiptFailed');
      this.error = message;
      return { ok: false, error: message };
    } finally {
      this.busy = false;
    }
  }

  customer(): Customer | undefined {
    return this.card?.customer;
  }
}
