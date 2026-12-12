import { demo as runtimeDemo, transport as runtimeTransport } from './runtime';
import { isTokenTransport, type Transport } from './transport';
import type { CommandMap, ImplementedCommand } from './types';

function invoke<C extends ImplementedCommand>(
  tr: Transport,
  cmd: C,
  req: CommandMap[C]['req'],
): Promise<CommandMap[C]['res']> {
  return tr.call<CommandMap[C]['req'], CommandMap[C]['res']>(cmd, req);
}

const none = {} as Record<string, never>;

/** Typed client over a Transport. Screens call `api.<area>.<method>`; they never see the transport. */
export function createApi(tr: Transport) {
  return {
    setToken(token: string | null): void {
      if (isTokenTransport(tr)) tr.setToken(token);
    },
    auth: {
      login: (req: CommandMap['auth_login']['req']) => invoke(tr, 'auth_login', req),
      logout: () => invoke(tr, 'auth_logout', none),
      approve: (req: CommandMap['auth_approve']['req']) => invoke(tr, 'auth_approve', req),
      restoreSession: () => invoke(tr, 'proto_session_get', none),
      demoUsers: () => invoke(tr, 'proto_demo_users', none),
    },
    admin: {
      users: () => invoke(tr, 'users_list', none),
      roles: () => invoke(tr, 'roles_list', none),
      company: () => invoke(tr, 'company_get', none),
      settings: () => invoke(tr, 'settings_get_all', none),
      numberSeries: () => invoke(tr, 'number_series_list', none),
      printerProfiles: () => invoke(tr, 'printer_profiles_list', none),
      backups: () => invoke(tr, 'backup_list', none),
    },
    items: {
      search: (req: CommandMap['items_search']['req']) => invoke(tr, 'items_search', req),
      get: (id: number) => invoke(tr, 'items_get', { id }),
    },
    customers: {
      search: (req: CommandMap['customers_search']['req']) => invoke(tr, 'customers_search', req),
      get: (id: number) => invoke(tr, 'customers_get', { id }),
    },
    suppliers: {
      search: (req: CommandMap['suppliers_search']['req']) => invoke(tr, 'suppliers_search', req),
    },
    refdata: { list: () => invoke(tr, 'refdata_list', none) },
    dashboard: { get: () => invoke(tr, 'dashboard_get', none) },
  };
}

export type Api = ReturnType<typeof createApi>;

export const api: Api = createApi(runtimeTransport);

/** Prototype-only handle for the demo panel and the "reset demo data" action. */
export const demoControls = runtimeDemo;
