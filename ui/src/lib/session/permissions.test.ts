import { describe, expect, it } from 'vitest';
import { hasAnyPermission, hasPermission } from './permissions';

describe('permission matching', () => {
  it('matches exact keys and wildcard grants', () => {
    expect(hasPermission(['sales.invoice.create'], 'sales.invoice.create')).toBe(true);
    expect(hasPermission(['sales.quotation.*'], 'sales.quotation.create')).toBe(true);
    expect(hasPermission(['settings.*'], 'settings.edit')).toBe(true);
    expect(hasPermission(['sales.invoice.create'], 'sales.invoice.void')).toBe(false);
  });
  it('a wildcard requirement means any permission in the group', () => {
    expect(hasPermission(['users.edit'], 'users.*')).toBe(true);
    expect(hasPermission(['backup.run'], 'settings.*')).toBe(false);
  });
  it('empty requirement is always granted', () => {
    expect(hasAnyPermission([], undefined)).toBe(true);
    expect(hasAnyPermission([], [])).toBe(true);
    expect(hasAnyPermission(['a.b'], ['x.y', 'a.b'])).toBe(true);
    expect(hasAnyPermission(['a.b'], ['x.y'])).toBe(false);
  });
});
