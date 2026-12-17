// Screen logic of the manual vouchers and the general journal (F16-FR-020..023). The backend
// rules are tested in Rust; these tests pin what the screens send and what they refuse first.
import { describe, expect, it } from 'vitest';
import type { GlAccount } from '../../lib/api/types';
import {
  autoReverseKey,
  canReverse,
  checkJournal,
  checkVoucher,
  emptyJournalDraft,
  emptyVoucherDraft,
  journalRequest,
  journalTotals,
  methodFor,
  methodsFor,
  nextAttempt,
  postableAccounts,
  reversalReasonProblem,
  sideOptions,
  voucherRequest,
  type JournalDraft,
  type VoucherDraft,
} from './voucher.logic';

const DATE = '2026-12-10';

function payment(over: Partial<VoucherDraft> = {}): VoucherDraft {
  return {
    ...emptyVoucherDraft('PAYMENT', DATE),
    side: 'cash:1',
    party: 'Landlord',
    lines: [{ accountId: '40', description: 'December rent', amount: 2_500_000 }],
    ...over,
  };
}

describe('F16-FR-020 payment and receipt methods follow the account chosen', () => {
  it('f16_fr_020_a_cash_account_takes_only_cash', () => {
    expect(methodsFor('PAYMENT', 'cash:1')).toEqual(['CASH']);
    expect(methodsFor('RECEIPT', 'cash:1')).toEqual(['CASH']);
  });
  it('f16_fr_020_a_bank_account_takes_cheque_or_bank_transfer_on_a_payment', () => {
    expect(methodsFor('PAYMENT', 'bank:2')).toEqual(['CHEQUE', 'BANK_TRANSFER']);
    expect(methodsFor('RECEIPT', 'bank:2')).toEqual(['BANK_TRANSFER']);
  });
  it('f16_fr_021_a_receipt_cannot_be_paid_by_cheque', () => {
    expect(methodsFor('RECEIPT', 'bank:2')).not.toContain('CHEQUE');
  });
  it('methodFor keeps a method the account allows and otherwise takes the first allowed', () => {
    expect(methodFor('PAYMENT', 'bank:2', 'CHEQUE')).toBe('CHEQUE');
    expect(methodFor('PAYMENT', 'cash:1', 'CHEQUE')).toBe('CASH');
  });
});

describe('F16-FR-020 payment and receipt checks before the round trip', () => {
  it('f16_fr_020_a_payment_needs_a_payee', () => {
    expect(checkVoucher(payment({ party: '  ' }))).toBe('voucher.error.payee');
  });
  it('f16_fr_020_a_payee_is_at_most_80_characters', () => {
    expect(checkVoucher(payment({ party: 'x'.repeat(81) }))).toBe('voucher.error.payeeLength');
  });
  it('f16_fr_021_a_receipt_needs_no_payer', () => {
    expect(checkVoucher({ ...payment({ party: '' }), kind: 'RECEIPT', side: 'cash:1' })).toBeNull();
  });
  it('f16_fr_020_every_line_needs_an_account_and_an_amount_above_zero', () => {
    expect(
      checkVoucher(payment({ lines: [{ accountId: '', description: '', amount: 100 }] })),
    ).toBe('voucher.error.lineAccount');
    expect(
      checkVoucher(payment({ lines: [{ accountId: '40', description: '', amount: 0 }] })),
    ).toBe('voucher.error.lineAmount');
  });
  it('f16_fr_020_a_method_that_does_not_fit_the_account_is_refused', () => {
    expect(checkVoucher(payment({ method: 'CHEQUE' }))).toBe('voucher.error.method');
  });
  it('f16_fr_020_a_valid_payment_has_no_problem', () => {
    expect(checkVoucher(payment())).toBeNull();
  });
});

describe('F16-FR-020 the gl_voucher_post request', () => {
  it('f16_fr_020_a_cheque_payment_sends_the_bank_account_and_the_method', () => {
    const req = voucherRequest(
      payment({ side: 'bank:2', method: 'CHEQUE', narration: '  Rent Dec  ' }),
      'req-1',
    );
    expect(req).toEqual({
      client_request_id: 'req-1',
      kind: 'PAYMENT',
      business_date: DATE,
      method: 'CHEQUE',
      bank_account_id: 2,
      lines: [{ account_id: 40, amount: 2_500_000, description: 'December rent' }],
      payee: 'Landlord',
      narration: 'Rent Dec',
    });
  });
  it('f16_fr_021_a_receipt_sends_the_cash_account_and_no_empty_payer', () => {
    const req = voucherRequest(
      {
        ...payment({ party: '', side: 'cash:1' }),
        kind: 'RECEIPT',
        lines: [{ accountId: '30', description: '', amount: 100_000 }],
      },
      'req-2',
    );
    expect(req.cash_account_id).toBe(1);
    expect(req.payee).toBeUndefined();
    expect(req.narration).toBeUndefined();
    expect(req.lines[0]).toEqual({ account_id: 30, amount: 100_000 });
  });
});

describe('F16-FR-022 transfers', () => {
  const transfer = (over: Partial<VoucherDraft> = {}): VoucherDraft => ({
    ...emptyVoucherDraft('TRANSFER', DATE),
    side: 'cash:1',
    toSide: 'bank:2',
    amount: 500_000,
    ...over,
  });

  it('f16_fr_022_cash_to_bank_is_a_valid_transfer', () => {
    expect(checkVoucher(transfer())).toBeNull();
    const req = voucherRequest(transfer(), 'tr-1');
    expect(req).toMatchObject({
      kind: 'TRANSFER',
      cash_account_id: 1,
      to_bank_account_id: 2,
      amount: 500_000,
      lines: [],
    });
    expect(req.method).toBeUndefined();
  });
  it('f16_fr_022_bank_to_cash_and_bank_to_bank_are_valid', () => {
    expect(checkVoucher(transfer({ side: 'bank:2', toSide: 'cash:1' }))).toBeNull();
    expect(checkVoucher(transfer({ side: 'bank:2', toSide: 'bank:3' }))).toBeNull();
    expect(voucherRequest(transfer({ side: 'bank:2', toSide: 'bank:3' }), 'x')).toMatchObject({
      bank_account_id: 2,
      to_bank_account_id: 3,
    });
  });
  it('f16_fr_022_a_transfer_needs_two_different_accounts_and_an_amount', () => {
    expect(checkVoucher(transfer({ toSide: 'cash:1' }))).toBe('voucher.error.sameAccount');
    expect(checkVoucher(transfer({ toSide: '' }))).toBe('voucher.error.toSide');
    expect(checkVoucher(transfer({ amount: 0 }))).toBe('voucher.error.amount');
  });
});

describe('F16-FR-023 general journal', () => {
  const line = (accountId: string, debit: number | null, credit: number | null, extra = {}) => ({
    accountId,
    debit,
    credit,
    description: '',
    partyType: '' as const,
    partyId: '',
    ...extra,
  });
  const journal = (
    lines: JournalDraft['lines'],
    over: Partial<JournalDraft> = {},
  ): JournalDraft => ({
    date: DATE,
    narration: 'Accrued electricity',
    lines,
    autoReverse: false,
    reversalDate: '',
    ...over,
  });

  it('f16_fr_023_a_balanced_journal_is_valid_and_sends_both_sides', () => {
    const d = journal([line('62', 40_000, null), line('24', null, 40_000)]);
    expect(checkJournal(d)).toBeNull();
    expect(journalTotals(d.lines)).toMatchObject({ debit: 40_000, credit: 40_000, balanced: true });
    expect(journalRequest(d, 'jv-1')).toEqual({
      client_request_id: 'jv-1',
      business_date: DATE,
      narration: 'Accrued electricity',
      lines: [
        { account_id: 62, debit: 40_000, credit: 0 },
        { account_id: 24, debit: 0, credit: 40_000 },
      ],
    });
  });
  it('f16_br_001_an_unbalanced_journal_is_refused_before_the_round_trip', () => {
    const d = journal([line('62', 40_000, null), line('24', null, 30_000)]);
    expect(checkJournal(d)).toBe('voucher.error.unbalanced');
    expect(journalTotals(d.lines).balanced).toBe(false);
  });
  it('f16_br_001_a_line_takes_a_debit_or_a_credit_not_both', () => {
    expect(checkJournal(journal([line('62', 100, 100), line('24', null, 100)]))).toBe(
      'voucher.error.oneSide',
    );
  });
  it('f16_fr_023_a_journal_needs_a_narration_and_two_lines', () => {
    expect(
      checkJournal(journal([line('62', 100, null), line('24', null, 100)], { narration: ' ' })),
    ).toBe('voucher.error.narration');
    expect(checkJournal(journal([line('62', 100, null)]))).toBe('voucher.error.journalLines');
  });
  it('f16_fr_023_a_party_tag_needs_its_number', () => {
    const d = journal([line('62', 100, null, { partyType: 'CUSTOMER' }), line('24', null, 100)]);
    expect(checkJournal(d)).toBe('voucher.error.partyId');
    const tagged = journal([
      line('62', 100, null, { partyType: 'CUSTOMER', partyId: '7' }),
      line('24', null, 100),
    ]);
    expect(journalRequest(tagged, 'x').lines[0]).toMatchObject({
      party_type: 'CUSTOMER',
      party_id: 7,
    });
  });
  it('empty journal lines are left out of the request', () => {
    const d = journal([line('62', 100, null), line('24', null, 100), line('', null, null)]);
    expect(journalRequest(d, 'x').lines).toHaveLength(2);
    expect(emptyJournalDraft(DATE).lines).toHaveLength(2);
  });

  it('f16_fr_023_automatic_reversal_is_sent_only_when_chosen_and_dated_after_the_journal', () => {
    const lines = [line('62', 40_000, null), line('24', null, 40_000)];
    const plain = journal(lines);
    expect(journalRequest(plain, 'x')).not.toHaveProperty('reversal_date');

    const auto = journal(lines, { autoReverse: true, reversalDate: '2026-12-31' });
    expect(checkJournal(auto)).toBeNull();
    expect(journalRequest(auto, 'x')).toMatchObject({ reversal_date: '2026-12-31' });
  });

  it('f16_fr_023_automatic_reversal_needs_a_date_after_the_journal_date', () => {
    const lines = [line('62', 40_000, null), line('24', null, 40_000)];
    expect(checkJournal(journal(lines, { autoReverse: true, reversalDate: '' }))).toBe(
      'journal.error.reversalDate',
    );
    expect(checkJournal(journal(lines, { autoReverse: true, reversalDate: DATE }))).toBe(
      'journal.error.reversalAfter',
    );
    expect(checkJournal(journal(lines, { autoReverse: true, reversalDate: '2026-12-01' }))).toBe(
      'journal.error.reversalAfter',
    );
  });

  it('f16_fr_023_the_register_maps_each_automatic_reversal_state_to_its_label', () => {
    expect(autoReverseKey('PENDING')).toBe('journal.auto.PENDING');
    expect(autoReverseKey('DONE')).toBe('journal.auto.DONE');
    expect(autoReverseKey('CANCELLED')).toBe('journal.auto.CANCELLED');
  });
});

describe('F16-BR-003 reversal reasons and reversible status', () => {
  it('f16_br_003_a_reversal_reason_is_3_to_200_characters', () => {
    expect(reversalReasonProblem('ab')).toBe('voucher.error.reason');
    expect(reversalReasonProblem('  abc  ')).toBeNull();
    expect(reversalReasonProblem('x'.repeat(201))).toBe('voucher.error.reasonLength');
  });
  it('f16_br_003_only_a_posted_item_can_be_reversed', () => {
    expect(canReverse('POSTED')).toBe(true);
    expect(canReverse('REVERSED')).toBe(false);
  });
});

describe('idempotent posting', () => {
  it('a retry of the same payload reuses the request id', () => {
    const body = { kind: 'PAYMENT', amount: 1 };
    const first = nextAttempt(null, body, () => 'id-1');
    expect(nextAttempt(first, body, () => 'id-2').id).toBe('id-1');
  });
  it('a changed payload gets a new request id', () => {
    const first = nextAttempt(null, { amount: 1 }, () => 'id-1');
    expect(nextAttempt(first, { amount: 2 }, () => 'id-2').id).toBe('id-2');
  });
});

describe('account choices', () => {
  const account = (over: Partial<GlAccount>): GlAccount =>
    ({
      id: 1,
      code: '6100',
      name: 'Rent',
      type: 'EXPENSE',
      sub_type: '',
      parent_id: null,
      is_control: false,
      control_kind: null,
      is_cash: false,
      is_bank: false,
      allow_manual: true,
      is_active: true,
      ...over,
    }) as GlAccount;

  it('F16-BR-002 control, inactive and non-manual accounts are not offered', () => {
    const list = postableAccounts([
      account({ id: 1 }),
      account({ id: 2, is_control: true, control_kind: 'AR' }),
      account({ id: 3, allow_manual: false }),
      account({ id: 4, is_active: false }),
    ]);
    expect(list.map((a) => a.id)).toEqual([1]);
  });

  it('side options list cash first, then banks, with encoded values', () => {
    expect(sideOptions([{ id: 1, name: 'Counter' }], [{ id: 2, name: 'Sampath' }])).toEqual([
      { value: 'cash:1', label: 'Counter' },
      { value: 'bank:2', label: 'Sampath' },
    ]);
  });
});
