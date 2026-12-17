// Pure rules of the recurring voucher screen (F16-FR-024): the template form, its checks before the
// call, the request it sends, and which due months can still be posted or skipped. The backend checks
// the same rules again; these checks only keep an obvious mistake off the wire.
import type {
  RecurringInstance,
  RecurringTemplate,
  RecurringTemplateInput,
} from '../../lib/api/contract/recurring';

export type TemplateLine = { accountId: number | ''; description: string; amount: number | null };

export type TemplateForm = {
  code: string;
  name: string;
  kind: 'PAYMENT' | 'RECEIPT';
  method: 'CASH' | 'BANK_TRANSFER';
  /** The cash account (CASH) or the bank account (BANK_TRANSFER). */
  accountId: number | '';
  payee: string;
  day: number | '';
  startPeriod: string;
  endPeriod: string;
  active: boolean;
  lines: TemplateLine[];
};

const PERIOD = /^\d{4}-(0[1-9]|1[0-2])$/;
const CODE = /^[A-Za-z0-9_-]{1,12}$/;

export function emptyForm(startPeriod: string): TemplateForm {
  return {
    code: '',
    name: '',
    kind: 'PAYMENT',
    method: 'BANK_TRANSFER',
    accountId: '',
    payee: '',
    day: 5,
    startPeriod,
    endPeriod: '',
    active: true,
    lines: [{ accountId: '', description: '', amount: null }],
  };
}

/** The form of a stored template, for editing. */
export function formFrom(t: RecurringTemplate): TemplateForm {
  const accountId = (t.method === 'CASH' ? t.cash_account_id : t.bank_account_id) ?? '';
  return {
    code: t.code,
    name: t.name,
    kind: t.kind === 'RECEIPT' ? 'RECEIPT' : 'PAYMENT',
    method: t.method === 'CASH' ? 'CASH' : 'BANK_TRANSFER',
    accountId,
    payee: t.payee ?? '',
    day: t.day_of_month,
    startPeriod: t.start_period,
    endPeriod: t.end_period ?? '',
    active: t.is_active,
    lines: t.lines.map((l) => ({
      accountId: l.account_id,
      description: l.description ?? '',
      amount: l.amount,
    })),
  };
}

/** The first problem with the form as an i18n key, or `null` when it can be sent. */
export function checkForm(f: TemplateForm): string | null {
  if (!CODE.test(f.code.trim())) return 'recurring.error.code';
  if (f.name.trim() === '' || f.name.trim().length > 80) return 'recurring.error.name';
  if (f.accountId === '') return 'recurring.error.account';
  if (typeof f.day !== 'number' || !Number.isInteger(f.day) || f.day < 1 || f.day > 28) {
    return 'recurring.error.day';
  }
  if (!PERIOD.test(f.startPeriod)) return 'recurring.error.period';
  if (f.endPeriod !== '') {
    if (!PERIOD.test(f.endPeriod) || f.endPeriod < f.startPeriod) {
      return 'recurring.error.endPeriod';
    }
  }
  if (f.lines.length === 0) return 'recurring.error.lines';
  for (const line of f.lines) {
    if (line.accountId === '' || line.amount === null || line.amount <= 0) {
      return 'recurring.error.lines';
    }
  }
  return null;
}

/** The request body of a checked form (amounts are cents; empty optional text is left out). */
export function toInput(f: TemplateForm): RecurringTemplateInput {
  const account = f.accountId === '' ? undefined : f.accountId;
  const payee = f.payee.trim();
  const description = (l: TemplateLine): string | undefined => {
    const d = l.description.trim();
    return d === '' ? undefined : d;
  };
  return {
    code: f.code.trim().toUpperCase(),
    name: f.name.trim(),
    kind: f.kind,
    method: f.method,
    cash_account_id: f.method === 'CASH' ? account : undefined,
    bank_account_id: f.method === 'BANK_TRANSFER' ? account : undefined,
    payee: payee === '' ? undefined : payee,
    day_of_month: Number(f.day),
    start_period: f.startPeriod,
    end_period: f.endPeriod === '' ? undefined : f.endPeriod,
    is_active: f.active,
    lines: f.lines.map((l) => ({
      account_id: Number(l.accountId),
      description: description(l),
      amount: l.amount ?? 0,
    })),
  };
}

/** The sum of the line amounts, in cents. */
export function linesTotal(lines: readonly TemplateLine[]): number {
  return lines.reduce((sum, l) => sum + (l.amount ?? 0), 0);
}

/** A due month can be posted or skipped only while it is a draft (F16-BR-012). */
export function canDecide(i: Pick<RecurringInstance, 'status'>): boolean {
  return i.status === 'DRAFT';
}

/** The i18n key of a due month's status. */
export function statusKey(status: string): string {
  return `recurring.status.${status.toLowerCase()}`;
}

/** The skip reason as the backend takes it (3 to 200 characters); `null` when it is not valid. */
export function skipReason(text: string): string | null {
  const reason = text.trim();
  return reason.length >= 3 && reason.length <= 200 ? reason : null;
}
