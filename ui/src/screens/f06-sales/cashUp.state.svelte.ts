import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { CashUp, CashUpDraft, Ymd } from '../../lib/api/types';
import { t } from '../../lib/i18n';

function newUuid(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `cashup-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

export type CashUpPostOutcome =
  | { ok: true; cashUp: CashUp }
  | { ok: false; approval: true; difference: number }
  | { ok: false; error: string };

/** Cash-up by denomination (S15, F06-FR-041). The backend computes expected cash and the difference. */
export class CashUpState {
  draft = $state<CashUpDraft | null>(null);
  date = $state<Ymd>('');
  userId = $state<number | undefined>(undefined);
  loading = $state(false);
  busy = $state(false);
  error = $state('');
  saved = $state.raw<CashUp | null>(null);

  constructor(
    private readonly savedTab: Record<string, unknown>,
    businessDate: Ymd,
    userId: number | undefined,
  ) {
    this.date = typeof savedTab.date === 'string' ? savedTab.date : businessDate;
    this.userId = typeof savedTab.user_id === 'number' ? savedTab.user_id : userId;
    if (typeof savedTab.client_request_id !== 'string') savedTab.client_request_id = newUuid();
  }

  private get requestId(): string {
    return typeof this.savedTab.client_request_id === 'string'
      ? this.savedTab.client_request_id
      : newUuid();
  }

  get expected(): number {
    return this.draft?.expected_cash ?? 0;
  }

  get counted(): number {
    return (this.draft?.denominations ?? []).reduce((a, d) => a + d.value * d.count, 0);
  }

  get difference(): number {
    return this.counted - this.expected;
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.draft = await api.cashUp.create({
        business_date: this.date || undefined,
        user_id: this.userId,
      });
      this.date = this.draft.business_date;
      this.userId = this.draft.user_id;
      this.savedTab.date = this.date;
      this.savedTab.user_id = this.userId;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCount(value: number, count: number): void {
    if (!this.draft) return;
    const row = this.draft.denominations.find((d) => d.value === value);
    if (row) row.count = Math.max(0, Math.floor(count));
    this.saved = null;
  }

  async post(approvalToken?: string): Promise<CashUpPostOutcome> {
    if (!this.draft) return { ok: false, error: t('common.loadFailed') };
    this.busy = true;
    this.error = '';
    try {
      const cashUp = await api.cashUp.post({
        draft: $state.snapshot(this.draft),
        approval_token: approvalToken,
        client_request_id: this.requestId,
      });
      this.saved = cashUp;
      this.savedTab.client_request_id = newUuid();
      return { ok: true, cashUp };
    } catch (e) {
      if (isApiError(e) && e.code === 'APPROVAL_REQUIRED') {
        const difference = Number(e.details?.['difference'] ?? this.difference);
        return { ok: false, approval: true, difference };
      }
      return { ok: false, error: isApiError(e) ? e.message : t('cashup.failed') };
    } finally {
      this.busy = false;
    }
  }
}
