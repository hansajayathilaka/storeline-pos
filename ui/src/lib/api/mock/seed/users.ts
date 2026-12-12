import type { DemoUser, RoleCode } from '../../types';

export interface SeedUser {
  id: number;
  code: string;
  full_name: string;
  role: RoleCode;
  /** Plain-text on purpose: authentication is deliberately fake in the prototype. */
  secret: string;
}

export const SEED_USERS: SeedUser[] = [
  { id: 1, code: 'OWNER', full_name: 'Sumudu Perera', role: 'OWNER', secret: '1111' },
  { id: 2, code: 'MGR', full_name: 'Nimali Fernando', role: 'MANAGER', secret: '2222' },
  { id: 3, code: 'CASH', full_name: 'Kasun Jayasinghe', role: 'CASHIER', secret: '3333' },
  { id: 4, code: 'STORE', full_name: 'Ranjith Bandara', role: 'STOREKEEPER', secret: '4444' },
  { id: 5, code: 'ACC', full_name: 'Dilani Wickramasinghe', role: 'ACCOUNTANT', secret: '5555' },
];

const ROLE_LABEL: Record<RoleCode, string> = {
  OWNER: 'Owner',
  MANAGER: 'Manager',
  CASHIER: 'Cashier',
  STOREKEEPER: 'Storekeeper',
  ACCOUNTANT: 'Accountant',
};

export function demoUsers(): DemoUser[] {
  return SEED_USERS.map((u) => ({
    code: u.code,
    full_name: u.full_name,
    role_name: ROLE_LABEL[u.role],
    role_code: u.role,
    pin: u.secret,
  }));
}
