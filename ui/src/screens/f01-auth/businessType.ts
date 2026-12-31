import { api } from '../../lib/api/client';
import { t } from '../../lib/i18n';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';

export type BusinessType = 'VEHICLE_PARTS' | 'GENERAL_RETAIL';
export const BUSINESS_TYPES: readonly BusinessType[] = ['VEHICLE_PARTS', 'GENERAL_RETAIL'];

/** Long enough to read while the dashboard opens behind it. */
const NOTICE_MS = 15_000;

/**
 * First run: switches the vehicle, mechanic and insurance modules off for a general retail shop. A
 * vehicle parts shop keeps the defaults (all on), so nothing is saved. Never throws: the Owner account
 * already exists. False means it was not saved: `businessTypeNotSaved` says where to change it.
 */
export async function applyBusinessType(type: BusinessType): Promise<boolean> {
  if (type === 'VEHICLE_PARTS') return true;
  const values = ['modules.vehicles', 'modules.mechanics', 'modules.insurance'].map((key) => ({
    key,
    value: false,
  }));
  try {
    // The Owner's session already exists while the recovery code is shown, but is not the current one yet.
    if (session.pendingSetup) api.setToken(session.pendingSetup.session.token);
    await api.admin.updateSettings({ values });
    session.applySettings(values);
    return true;
  } catch {
    return false;
  }
}

export function businessTypeNotSaved(): void {
  toasts.show(t('setup.businessTypeFailed'), 'warning', NOTICE_MS);
}
