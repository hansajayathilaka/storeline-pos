import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  BankAccount,
  CashAccount,
  CommissionPaymentMethod,
  MechanicCard,
  MechanicSummary,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

export type MechanicMode = 'list' | 'card';

/** The action form open on the card, if any. */
export type MechanicForm = 'none' | 'settle' | 'pay' | 'reverse';

/** `YYYY-MM` with a real month. */
const MONTH = /^\d{4}-(0[1-9]|1[0-2])$/;

/** The month before today's, `YYYY-MM`, in the device's calendar (the server settles by its own). */
export function previousMonth(today: Date): string {
  const d = new Date(today.getFullYear(), today.getMonth() - 1, 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
}

export class MechanicsState {
  rows = $state.raw<MechanicSummary[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  mode = $state<MechanicMode>('list');
  card = $state.raw<MechanicCard | null>(null);

  // The card's actions.
  form = $state<MechanicForm>('none');
  busy = $state(false);
  formError = $state('');
  notice = $state('');
  settleMonth = $state('');
  payMethod = $state<CommissionPaymentMethod>('CASH');
  payAccountId = $state<number | null>(null);
  reverseReason = $state('');
  cashAccounts = $state.raw<CashAccount[]>([]);
  bankAccounts = $state.raw<BankAccount[]>([]);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
    if (saved.mode === 'card' || saved.mode === 'list') this.mode = saved.mode;
  }

  private persist(): void {
    this.saved.cursor = this.cursor;
    this.saved.mode = this.mode;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.mechanics.overview();
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.persist();
  }

  async open(index?: number): Promise<void> {
    const row = index === undefined ? this.rows[this.cursor] : this.rows[index];
    if (!row) return;
    try {
      this.card = await api.mechanics.card(row.mechanic.id);
      this.mode = 'card';
      this.closeForm();
      this.notice = '';
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  back(): void {
    this.mode = 'list';
    this.card = null;
    this.closeForm();
    this.persist();
  }

  /** Escape closes an open form first; on the card with no form open it goes back to the list. */
  get formOpen(): boolean {
    return this.form !== 'none';
  }

  closeForm(): void {
    this.form = 'none';
    this.formError = '';
  }

  /** Opens an action form on the card. Pay loads the accounts; reverse needs a payment to reverse. */
  async openForm(form: Exclude<MechanicForm, 'none'>): Promise<void> {
    if (!this.card) return;
    this.formError = '';
    this.notice = '';
    if (form === 'settle') {
      this.settleMonth = previousMonth(new Date());
    }
    if (form === 'pay') {
      await this.loadAccounts();
      this.setPayMethod('CASH');
    }
    if (form === 'reverse') {
      this.reverseReason = '';
      if (this.latestPaymentId() === null) {
        this.formError = t('mech.noPaymentToReverse');
        return;
      }
    }
    this.form = form;
  }

  /** The most recent payment on the card (the one a reversal would undo), or null. */
  latestPaymentId(): number | null {
    const ids = (this.card?.entries ?? [])
      .filter((e) => e.status === 'PAID' && e.payment_id != null)
      .map((e) => e.payment_id as number);
    return ids.length === 0 ? null : Math.max(...ids);
  }

  private async loadAccounts(): Promise<void> {
    if (this.cashAccounts.length > 0 || this.bankAccounts.length > 0) return;
    try {
      const [cash, bank] = await Promise.all([
        api.cashAccounts.list({ include_inactive: false }),
        api.bankAccounts.list({ include_inactive: false }),
      ]);
      this.cashAccounts = cash;
      this.bankAccounts = bank;
    } catch (e) {
      this.formError = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  setPayMethod(method: CommissionPaymentMethod): void {
    this.payMethod = method;
    if (method === 'CASH') this.payAccountId = this.cashAccounts[0]?.id ?? null;
    else if (method === 'BANK_TRANSFER') this.payAccountId = this.bankAccounts[0]?.id ?? null;
    else this.payAccountId = null;
  }

  /** Settle the tier month. The screen shows what was posted. */
  async submitSettle(): Promise<void> {
    if (!this.card) return;
    const month = this.settleMonth.trim();
    if (!MONTH.test(month)) {
      this.formError = t('mech.invalidMonth');
      return;
    }
    await this.act(async () => {
      const s = await api.mechanics.tierSettle({
        mechanic_id: this.card!.mechanic.id,
        month,
      });
      this.notice = t('mech.settled', {
        month: s.month,
        commission: String(s.commission),
        adjustment: String(s.adjustment),
      });
    });
  }

  /** Pay every payable entry. Cash and bank need their account; set-off needs none here. */
  async submitPay(): Promise<void> {
    if (!this.card) return;
    if (this.payMethod === 'CASH' && this.payAccountId === null) {
      this.formError = t('mech.needCashAccount');
      return;
    }
    if (this.payMethod === 'BANK_TRANSFER' && this.payAccountId === null) {
      this.formError = t('mech.needBankAccount');
      return;
    }
    const mechanicId = this.card.mechanic.id;
    await this.act(async () => {
      const p = await api.mechanics.pay({
        mechanic_id: mechanicId,
        method: this.payMethod,
        cash_account_id: this.payMethod === 'CASH' ? this.payAccountId : null,
        bank_account_id: this.payMethod === 'BANK_TRANSFER' ? this.payAccountId : null,
      });
      this.notice = t('mech.paidAs', { number: p.number });
    });
  }

  /** Reverse the latest payment with a reason. */
  async submitReverse(): Promise<void> {
    const paymentId = this.latestPaymentId();
    if (paymentId === null) {
      this.formError = t('mech.noPaymentToReverse');
      return;
    }
    const reason = this.reverseReason.trim();
    if (reason === '') {
      this.formError = t('mech.reasonRequired');
      return;
    }
    await this.act(async () => {
      const p = await api.mechanics.reversePayment({ payment_id: paymentId, reason });
      this.notice = t('mech.reversed', { number: p.number });
    });
  }

  /** Runs one action, then reloads the card and the overview. */
  private async act(run: () => Promise<void>): Promise<void> {
    this.busy = true;
    this.formError = '';
    try {
      await run();
      this.closeForm();
      if (this.card) this.card = await api.mechanics.card(this.card.mechanic.id);
      await this.run();
    } catch (e) {
      this.formError = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.busy = false;
    }
  }
}
