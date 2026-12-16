// Helpers of the F16 ledger screens. The rules themselves are in Rust (F16-BR-007, F16-BR-008);
// these tests cover how the screens read the choice, the reason and the backend's error codes.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../../lib/api/transport';
import {
  adjustmentAmountIsValid,
  decodeBookChoice,
  encodeBookChoice,
  ledgerErrorKey,
  monthStart,
  needsDifferenceReason,
  openDraftId,
  rangeIsOrdered,
  reasonIsValid,
} from './ledger.logic';

describe('ledger helpers', () => {
  it('f16_fr_030_book_choice_round_trips_cash_and_bank', () => {
    expect(encodeBookChoice({ kind: 'CASH', id: 12 })).toBe('cash:12');
    expect(decodeBookChoice('bank:3')).toEqual({ kind: 'BANK', id: 3 });
    expect(decodeBookChoice('cheque:3')).toBeNull();
    expect(decodeBookChoice('')).toBeNull();
  });

  it('f16_br_007_reason_is_three_to_two_hundred_characters', () => {
    expect(reasonIsValid('  ab ')).toBe(false);
    expect(reasonIsValid('abc')).toBe(true);
    expect(reasonIsValid('x'.repeat(200))).toBe(true);
    expect(reasonIsValid('x'.repeat(201))).toBe(false);
  });

  it('f16_br_007_only_a_non_zero_difference_needs_a_reason', () => {
    expect(needsDifferenceReason(0)).toBe(false);
    expect(needsDifferenceReason(-150)).toBe(true);
  });

  it('f16_fr_032_adjustment_amount_must_be_a_positive_whole_cents_value', () => {
    expect(adjustmentAmountIsValid(0)).toBe(false);
    expect(adjustmentAmountIsValid(2500)).toBe(true);
    expect(adjustmentAmountIsValid(12.5)).toBe(false);
  });

  it('f16_fr_030_range_is_ordered_and_month_start_is_the_first', () => {
    expect(rangeIsOrdered('2026-12-01', '2026-12-16')).toBe(true);
    expect(rangeIsOrdered('2026-12-17', '2026-12-16')).toBe(false);
    expect(rangeIsOrdered('', '2026-12-16')).toBe(true);
    expect(monthStart('2026-12-16')).toBe('2026-12-01');
  });

  it('f16_br_008_a_refused_start_names_the_open_draft', () => {
    const fault = new ApiFault({
      code: 'CONFLICT',
      message: 'This bank account already has a draft reconciliation',
      details: { reason: 'RECONCILIATION_IN_PROGRESS', reconciliation_id: 41 },
    });
    expect(openDraftId(fault)).toBe(41);
    expect(ledgerErrorKey(fault)).toBe('ledger.error.recInProgress');
    expect(
      openDraftId(
        new ApiFault({ code: 'CONFLICT', message: 'x', details: { reason: 'NOT_DRAFT' } }),
      ),
    ).toBeNull();
    expect(ledgerErrorKey(new Error('plain'))).toBeNull();
  });
});
