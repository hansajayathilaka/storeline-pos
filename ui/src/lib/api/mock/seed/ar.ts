import type { ArEntry, ArOpenItem, Customer } from '../../types';
import { addDays } from '../../../format/date';

export interface SeededAr {
  open_items: ArOpenItem[];
  entries: ArEntry[];
}

/**
 * Opening receivables (F10-FR-010). Every customer balance becomes one or two debit open items:
 * an overdue part due in the past and a current part due after the customer's credit days.
 * Sum(open_amount) therefore equals the seeded balance, and the overdue sum equals the seeded overdue.
 */
export function buildAr(customers: Customer[], today: string): SeededAr {
  const open_items: ArOpenItem[] = [];
  const entries: ArEntry[] = [];
  let itemId = 0;
  let entryId = 0;

  for (const c of customers) {
    if (c.balance <= 0) continue;
    const overdue = Math.min(c.overdue, c.balance);
    const current = c.balance - overdue;
    const parts: { amount: number; doc_date: string; due_date: string }[] = [];
    if (overdue > 0) {
      parts.push({ amount: overdue, doc_date: addDays(today, -46), due_date: addDays(today, -16) });
    }
    if (current > 0) {
      parts.push({
        amount: current,
        doc_date: addDays(today, -12),
        due_date: addDays(today, Math.max(1, c.credit_days || 30)),
      });
    }
    parts.forEach((p, i) => {
      const docNo = parts.length > 1 ? `OB-${c.code}-${i + 1}` : `OB-${c.code}`;
      itemId += 1;
      entryId += 1;
      open_items.push({
        id: itemId,
        customer_id: c.id,
        doc_type: 'OPENING',
        doc_id: null,
        doc_no: docNo,
        doc_date: p.doc_date,
        due_date: p.due_date,
        original_amount: p.amount,
        open_amount: p.amount,
        status: 'OPEN',
        overdue_days: 0,
      });
      entries.push({
        id: entryId,
        customer_id: c.id,
        business_date: p.doc_date,
        doc_type: 'OPENING',
        doc_id: null,
        doc_no: docNo,
        description: 'Opening balance',
        debit: p.amount,
        credit: 0,
        running_balance: 0,
      });
    });
  }

  return { open_items, entries };
}
