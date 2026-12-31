import type { Cents, Iso, Ymd } from './common';
import type { AppStatus } from '../generated/AppStatus';
import type { SetupOwnerRequest } from '../generated/SetupOwnerRequest';
import type { SetupOwnerResponse } from '../generated/SetupOwnerResponse';

/** `app_status` (Public): `setup_required` while no active Owner exists (F01-AC-001). */
export type { AppStatus, SetupOwnerRequest, SetupOwnerResponse };

export type RoleCode = 'OWNER' | 'MANAGER' | 'CASHIER' | 'STOREKEEPER' | 'ACCOUNTANT';

export interface SessionUser {
  id: number;
  code: string;
  full_name: string;
  roles: string[];
}

/** PA-10: auth_login returns permissions, business date and non-secret settings. */
export interface Session {
  token: string;
  user: SessionUser;
  permissions: string[];
  business_date: Ymd;
  settings: Record<string, unknown>;
}

export interface LoginRequest {
  user_code: string;
  secret: string;
}

export interface User {
  id: number;
  code: string;
  full_name: string;
  role_codes: string[];
  is_active: boolean;
  last_login_at: Iso | null;
  /** Set while too many failed sign-ins keep the user out (SEC-003). */
  locked_until?: Iso | null;
}

export interface Role {
  code: string;
  name: string;
  permissions: string[];
  allows_pin: boolean;
  idle_minutes: number;
}

export interface PermissionDef {
  key: string;
  module: string;
  description: string;
}

export interface UsersCreateRequest {
  code: string;
  full_name: string;
  role_codes: string[];
  secret: string;
}

export interface UsersUpdateRequest {
  id: number;
  full_name: string;
  role_codes: string[];
  is_active?: boolean;
}

export interface UsersDeactivateRequest {
  id: number;
}

export interface UsersResetSecretRequest {
  id: number;
  secret: string;
}

export interface RolesUpdateRequest {
  code: string;
  name?: string;
  permissions: string[];
  allows_pin?: boolean;
  idle_minutes?: number;
}

/** F21 audit row written by the mock administration commands. */
export interface AuditEntry {
  id: number;
  at: Iso;
  user_code: string;
  action: string;
  entity: string;
  detail: string;
}

export interface ApproveRequest {
  action: string;
  approver_code: string;
  secret: string;
  reason: string;
  /**
   * The entity the approval is for (`item` + id for a last-cost change). A
   * bound token is refused for any other entity. Required for
   * `items.last_cost.approve`.
   */
  entity_type?: string;
  entity_id?: number;
}
export interface ApproveResponse {
  approval_token: string;
  approver_name: string;
  expires_at: Iso;
}

/** Prototype only: the login screen prints demo users and PINs (plan §1). Not a real command. */
export interface DemoUser {
  code: string;
  full_name: string;
  role_name: string;
  role_code: RoleCode;
  pin: string;
}

/** One backup run (F20). The backend sends every field; the optional ones are null for a failed run. */
export interface BackupInfo {
  id: number;
  finished_at: Iso;
  ok: boolean;
  size_bytes: number;
  kind: 'AUTO' | 'MANUAL' | 'PRE_UPGRADE' | 'SAFETY';
  file_name?: string | null;
  sha256?: string | null;
  verified?: boolean;
  error?: string | null;
  targets?: string[];
  /** Rotation removed the file; the run stays in the history. */
  pruned: boolean;
}

export type { Cents };
