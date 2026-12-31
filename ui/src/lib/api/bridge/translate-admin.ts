// Pure translations for F01 (auth, users, roles), F02 (company, settings, number series,
// printers) and F21 (audit). Each takes a generated backend DTO and returns the UI shape, or
// the backend request for a UI request. No transport here, so the functions are unit-tested.
import type { BackendRequest, BackendResponse } from './backend';
import type {
  AuditPage,
  AuditSearchRequest,
  CompanyProfile,
  NumberSeries,
  NumberSeriesUpdateRequest,
  PermissionDef,
  PrinterProfile,
  Role,
  RolesUpdateRequest,
  Session,
  SettingDef,
  User,
  UsersCreateRequest,
  UsersResetSecretRequest,
  UsersUpdateRequest,
} from '../contract';

type BSession = BackendResponse<'auth_login'>;
type BUser = BackendResponse<'users_get'>;
type BRole = BackendResponse<'roles_get'>;
type BSetting = BackendResponse<'settings_get_all'>['settings'][number];
type BSeries = BackendResponse<'number_series_list'>['series'][number];
type BProfile = BackendResponse<'printer_profiles_list'>['profiles'][number];
type BAudit = BackendResponse<'audit_search'>;

export function sessionFromBackend(s: BSession): Session {
  return {
    token: s.token,
    user: { id: s.user.id, code: s.user.code, full_name: s.user.full_name, roles: s.user.roles },
    permissions: s.permissions,
    business_date: s.business_date,
    settings: s.settings,
  };
}

export function userFromBackend(u: BUser): User {
  return {
    id: u.id,
    code: u.code,
    full_name: u.full_name,
    role_codes: u.role_codes,
    is_active: u.is_active,
    last_login_at: u.last_login_at,
    locked_until: u.locked_until,
  };
}

/** `users_create`: the UI's `secret` is the backend `password`; `client_request_id` is new per call. */
export function usersCreateToBackend(
  req: UsersCreateRequest,
  newId: () => string,
): BackendRequest<'users_create'> {
  return {
    client_request_id: newId(),
    code: req.code,
    full_name: req.full_name,
    role_codes: req.role_codes,
    password: req.secret,
  };
}

/** `users_update`: the UI sends no `row_version`, so the backend does not check for a concurrent edit. */
export function usersUpdateToBackend(req: UsersUpdateRequest): BackendRequest<'users_update'> {
  const out: BackendRequest<'users_update'> = {
    id: req.id,
    full_name: req.full_name,
    role_codes: req.role_codes,
  };
  if (req.is_active !== undefined) out.is_active = req.is_active;
  return out;
}

export function resetSecretToBackend(
  req: UsersResetSecretRequest,
): BackendRequest<'users_reset_secret'> {
  return { id: req.id, password: req.secret };
}

export function roleFromBackend(r: BRole): Role {
  return {
    code: r.code,
    name: r.name,
    permissions: r.permissions,
    allows_pin: r.allows_pin,
    idle_minutes: r.idle_minutes,
  };
}

export function roleUpdateToBackend(req: RolesUpdateRequest): BackendRequest<'roles_update'> {
  const out: BackendRequest<'roles_update'> = { code: req.code, permissions: req.permissions };
  if (req.name !== undefined) out.name = req.name;
  if (req.allows_pin !== undefined) out.allows_pin = req.allows_pin;
  if (req.idle_minutes !== undefined) out.idle_minutes = req.idle_minutes;
  return out;
}

/** The backend sends `description_key`; the UI shows it as the description text. */
export function permissionFromBackend(
  p: BackendResponse<'permissions_catalogue'>['permissions'][number],
): PermissionDef {
  return { key: p.key, module: p.module, description: p.description_key };
}

export function companyFromBackend(c: BackendResponse<'company_get'>): CompanyProfile {
  return {
    business_name: c.business_name,
    proprietor: c.proprietor,
    address1: c.address1,
    address2: c.address2,
    address3: c.address3,
    phone1: c.phone1,
    phone2: c.phone2,
    email: c.email,
    registration_no: c.registration_no,
    tax_registration_no: c.tax_registration_no,
    tagline: c.tagline,
    document_footer: c.document_footer,
  };
}

export function settingFromBackend(s: BSetting): SettingDef {
  const out: SettingDef = {
    key: s.key,
    module: s.module,
    type: s.type,
    value: s.value,
    default: s.default,
    options: s.options,
    description: s.description_key,
    owner_only: s.owner_only,
  };
  if (s.min !== undefined && s.min !== null) out.min = s.min;
  if (s.max !== undefined && s.max !== null) out.max = s.max;
  return out;
}

export function numberSeriesFromBackend(s: BSeries): NumberSeries {
  return {
    doc_type: s.doc_type,
    prefix: s.prefix,
    next_number: s.next_number,
    padding: s.padding,
    yearly_reset: s.yearly_reset,
    last_used: s.last_used,
    // The backend keeps no timestamp per series; the UI type allows null.
    updated_at: null,
  };
}

export function numberSeriesUpdateToBackend(
  req: NumberSeriesUpdateRequest,
): BackendRequest<'number_series_update'> {
  return {
    doc_type: req.doc_type,
    prefix: req.prefix,
    next_number: req.next_number,
    padding: req.padding,
    yearly_reset: req.yearly_reset,
  };
}

export function printerProfileFromBackend(p: BProfile): PrinterProfile {
  return {
    id: p.id,
    name: p.name,
    kind: p.kind,
    columns: p.columns,
    is_default: p.is_default,
    details: {
      os_printer_name: p.os_printer_name ?? '',
      lines_per_page: p.lines_per_page,
      condensed: p.condensed,
      cut_paper: p.cut_paper,
      drawer_kick: p.drawer_kick,
      is_active: p.is_active,
    },
  };
}

/** `audit_search`: the UI filter is a subset of the backend filter, with the same field names. */
export function auditSearchToBackend(req: AuditSearchRequest): BackendRequest<'audit_search'> {
  const out: BackendRequest<'audit_search'> = { filter: { ...req.filter } };
  if (req.limit !== undefined) out.limit = req.limit;
  if (req.offset !== undefined) out.offset = req.offset;
  return out;
}

export function auditPageFromBackend(p: BAudit): AuditPage {
  return {
    rows: p.rows.map((r) => ({
      id: r.id,
      at: r.at,
      user_code: r.user_code,
      action: r.action,
      entity: r.entity ?? '',
      detail: r.detail ?? '',
    })),
    total: p.total,
    limit: p.limit,
    offset: p.offset,
  };
}
