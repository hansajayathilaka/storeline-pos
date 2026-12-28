import type { MechanicCard, MechanicSummary } from '../../types';
import { addDays } from '../../../format/date';
import { fail, requirePermission, type HandlerTable } from './context';

export const mechanicHandlers: HandlerTable = {
  mechanics_create(ctx, req) {
    requirePermission(ctx, 'mechanics.manage');
    const code = req.code.trim().toUpperCase();
    const name = req.name.trim();
    if (code === '') fail('VALIDATION', 'Enter the mechanic code.', { field: 'code' });
    if (name === '') fail('VALIDATION', 'Enter the mechanic name.', { field: 'name' });
    if (ctx.db.mechanics.some((m) => m.code === code)) {
      fail('CONFLICT', `Mechanic code ${code} is already used`);
    }
    const mechanic = {
      id: Math.max(0, ...ctx.db.mechanics.map((m) => m.id)) + 1,
      code,
      name,
      garage_name: (req.garage_name ?? '').trim(),
      mobile: (req.mobile ?? '').trim(),
      commission_bp: 0,
      is_active: true,
    };
    ctx.db.mechanics.push(mechanic);
    return structuredClone(mechanic);
  },

  mechanics_overview(ctx) {
    requirePermission(ctx, 'mechanics.manage');
    return ctx.db.mechanics
      .filter((m) => m.is_active)
      .map<MechanicSummary>((mechanic) => {
        const entries = ctx.db.commission_entries.filter((e) => e.mechanic_id === mechanic.id);
        const commission_earned = entries
          .filter((e) => e.status !== 'REVERSED')
          .reduce((a, e) => a + e.amount, 0);
        const commission_paid = entries
          .filter((e) => e.status === 'PAID')
          .reduce((a, e) => a + e.amount, 0);
        return {
          mechanic: structuredClone(mechanic),
          commission_earned,
          commission_paid,
          balance_due: commission_earned - commission_paid,
        };
      });
  },

  mechanics_card(ctx, req) {
    requirePermission(ctx, 'mechanics.manage');
    const mechanic = ctx.db.mechanics.find((m) => m.id === req.id);
    if (!mechanic) fail('NOT_FOUND', 'That mechanic no longer exists.');
    const period_from = addDays(ctx.db.anchor_date, -30);
    const period_to = ctx.db.anchor_date;
    const entries = ctx.db.commission_entries
      .filter((e) => e.mechanic_id === mechanic.id)
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const inPeriod = entries.filter(
      (e) => e.business_date >= period_from && e.business_date <= period_to,
    );
    const commission_earned = entries
      .filter((e) => e.status !== 'REVERSED')
      .reduce((a, e) => a + e.amount, 0);
    const commission_paid = entries
      .filter((e) => e.status === 'PAID')
      .reduce((a, e) => a + e.amount, 0);
    const card: MechanicCard = {
      mechanic: structuredClone(mechanic),
      period_from,
      period_to,
      attributed_sales: inPeriod
        .filter((e) => e.status !== 'REVERSED')
        .reduce((a, e) => a + e.base_amount, 0),
      commission_earned,
      commission_paid,
      balance_due: commission_earned - commission_paid,
      entries: structuredClone(entries),
    };
    return card;
  },
};
