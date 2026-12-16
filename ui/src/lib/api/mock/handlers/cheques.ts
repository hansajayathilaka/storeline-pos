import type { Cheque } from '../../types';
import { addDays } from '../../../format/date';
import { nextId, syncCustomer } from '../rules/ar';
import { writeAudit } from './audit';
import { fail, requirePermission, type HandlerTable } from './context';

const PERMISSION = 'cheques.manage';

function clone(c: Cheque): Cheque {
  return structuredClone(c);
}

export const chequeHandlers: HandlerTable = {
  cheques_search(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const today = ctx.db.anchor_date;
    const next7 = addDays(today, 7);
    const q = (req.query ?? '').trim().toUpperCase();
    return ctx.db.cheques
      .filter((c) => {
        if (req.status !== undefined && c.status !== req.status) return false;
        if (req.direction !== undefined && c.direction !== req.direction) return false;
        if (req.party_id !== undefined && c.customer_id !== req.party_id) return false;
        const due = c.status === 'RECEIVED' || c.status === 'PDC';
        if (req.due === 'TODAY' && !(due && c.cheque_date === today)) return false;
        if (req.due === 'OVERDUE' && !(due && c.cheque_date < today)) return false;
        if (req.due === 'NEXT7' && !(due && c.cheque_date >= today && c.cheque_date <= next7))
          return false;
        if (
          q !== '' &&
          !`${c.cheque_no} ${c.payee} ${c.bank} ${c.customer_name ?? ''} ${c.supplier_name ?? ''}`
            .toUpperCase()
            .includes(q)
        )
          return false;
        return true;
      })
      .slice()
      .sort((a, b) => a.cheque_date.localeCompare(b.cheque_date) || a.id - b.id)
      .slice(0, Math.max(1, Math.min(req.limit ?? 200, 500)))
      .map(clone);
  },

  cheque_action(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const cheque = ctx.db.cheques.find((c) => c.id === req.cheque_id);
    if (!cheque) fail('NOT_FOUND', 'That cheque no longer exists.');
    const today = ctx.db.anchor_date;
    if (req.action !== 'DEPOSIT' && req.action !== 'CLEAR' && req.action !== 'RETURN') {
      fail('NOT_FOUND', 'This cheque action is not in the prototype. The real backend has it.');
    }

    if (req.action === 'DEPOSIT') {
      if (cheque.status !== 'RECEIVED' && cheque.status !== 'PDC') {
        fail('VALIDATION', 'Only a received cheque can be deposited.');
      }
      if (cheque.cheque_date > today) {
        fail(
          'VALIDATION',
          `This post-dated cheque can only be deposited on or after ${cheque.cheque_date}.`,
        );
      }
      cheque.status = 'DEPOSITED';
      cheque.deposit_id ??= nextId(ctx.db.cheques);
    } else if (req.action === 'CLEAR') {
      if (cheque.status !== 'DEPOSITED' && cheque.status !== 'ISSUED') {
        fail('VALIDATION', 'Only a deposited or issued cheque can be cleared.');
      }
      cheque.status = 'CLEARED';
    } else if (req.action === 'RETURN') {
      if (cheque.status !== 'DEPOSITED') {
        fail('VALIDATION', 'Only a deposited cheque can be returned.');
      }
      // The prototype keeps one text reason: the note if given, else the bounce reason.
      const reason = (req.reason ?? req.return_reason ?? '').trim();
      if (reason === '') fail('VALIDATION', 'Enter a reason for the return.', { field: 'reason' });
      cheque.status = 'RETURNED';
      cheque.return_reason = reason;
      if (cheque.customer_id !== null) {
        const amount = cheque.amount + cheque.charges;
        ctx.db.ar_open_items.push({
          id: nextId(ctx.db.ar_open_items),
          customer_id: cheque.customer_id,
          doc_type: 'ADJUSTMENT',
          doc_id: cheque.id,
          doc_no: `CHQ-${cheque.cheque_no}`,
          doc_date: today,
          due_date: today,
          original_amount: amount,
          open_amount: amount,
          status: 'OPEN',
          overdue_days: 0,
        });
        ctx.db.ar_entries.push({
          id: nextId(ctx.db.ar_entries),
          customer_id: cheque.customer_id,
          business_date: today,
          doc_type: 'CHEQUE_RETURN',
          doc_id: cheque.id,
          doc_no: `CHQ-${cheque.cheque_no}`,
          description: `Returned cheque ${cheque.cheque_no}`,
          debit: amount,
          credit: 0,
          running_balance: 0,
        });
        syncCustomer(ctx.db, cheque.customer_id, today);
      }
    }
    writeAudit(ctx, req.action, 'cheque', `${cheque.cheque_no} → ${cheque.status}`);
    return clone(cheque);
  },
};
