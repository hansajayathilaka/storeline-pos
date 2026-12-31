// The bridge's route table: one entry per UI command (`CommandMap`). Every UI command is either
// mapped to real backend commands (MAPPED) or listed with the reason it is not wired (UNMAPPED).
// The compile-time check at the bottom fails the build when a UI command is in neither list.
// Nothing is sent for an unlisted or unwired command: the bridge answers NOT_IMPLEMENTED.
import type { CommandMap, ImplementedCommand } from '../types';
import { DIRECT_COMMANDS, type DirectCommand } from '../contract/direct';
import type { ApiFault, Transport } from '../transport';
import type { RefEntry } from '../generated/RefEntry';
import type { RefKind } from '../generated/RefKind';
import { anyByName, activeByName, type RefCache } from './refs';
import type { RequestIds } from '../../util/requestId';
import { bridgeFault, fieldFault, notImplemented, send, type BackendResponse } from './backend';
import type { Empty } from '../generated/Empty';
import * as admin from './translate-admin';
import * as master from './translate-master';
import * as stock from './translate-stock';
import * as purchasing from './translate-purchasing';
import * as sales from './translate-sales';
import * as recv from './translate-receivables';
import * as payables from './translate-payables';
import * as labels from './translate-labels';
import type { LabelSource } from '../contract/p1';
import type { DocType } from '../generated/DocType';
import * as printing from './translate-printing';
import * as reports from './translate-reports';
import * as quotations from './translate-quotations';
import * as stockCounts from './translate-stock-counts';
import * as insurance from './translate-insurance';
import type { GrnDraft } from '../contract/purchasing';
import type { InvoiceDraft, PrintDocType, Tender } from '../contract/documents';
import type { ReceiptTenderInput } from '../contract/receivables';
import type { SalesReturnDraft, ChequeActionRequest } from '../contract/p1';
import type { CountScopeInput } from '../contract/inventory';

export interface BridgeContext {
  backend: Transport;
  refs: RefCache;
  newId: () => string;
  /** For writes whose UI command carries no request id: a retry of the same request keeps its id. */
  ids: RequestIds;
}

export type Route<C extends ImplementedCommand> = (
  ctx: BridgeContext,
  req: CommandMap[C]['req'],
) => Promise<CommandMap[C]['res']>;

/** Declares a route with its UI command, so `req` is typed from that command's `CommandMap` entry. */
function route<C extends ImplementedCommand>(_cmd: C, fn: Route<C>): Route<C> {
  return fn;
}

/** The commands sent as they are (../contract/direct): same name, same request, same response. */
function directRoutes(): { [K in DirectCommand]: Route<K> } {
  const pass =
    <K extends DirectCommand>(cmd: K): Route<K> =>
    (ctx, req) =>
      ctx.backend.call(cmd, req);
  return Object.fromEntries(DIRECT_COMMANDS.map((cmd) => [cmd, pass(cmd)])) as {
    [K in DirectCommand]: Route<K>;
  };
}

/** The empty request body (`{}`) for commands that take no arguments. */
const NONE = {} as Empty;

/**
 * Resolve a UI name to an id. `undefined` when the name is absent or blank; `null` when it is not in
 * the list. `activeOnly` is for writes (a new item cannot use a retired make); filters match any entry.
 */
function nameId(
  entries: RefEntry[],
  name: string | undefined,
  activeOnly = false,
): number | undefined | null {
  if (name === undefined || name.trim() === '') return undefined;
  const found = activeOnly ? activeByName(entries, name.trim()) : anyByName(entries, name.trim());
  return found?.id ?? null;
}

async function unitAllowsDecimals(ctx: BridgeContext, unit: string): Promise<boolean> {
  const units = await ctx.refs.entries('UNIT');
  return units.find((u) => u.code === unit)?.allows_decimal ?? false;
}

/** A unit is keyed by its code, every other list by id (F03 §7). */
function refKey(kind: string, id: number, code?: string): { id?: number; code?: string } {
  return kind === 'UNIT' ? { code } : { id };
}

async function refEntries(ctx: BridgeContext, kind: RefKind): Promise<RefEntry[]> {
  return ctx.refs.entries(kind);
}

async function equivalentItems(
  ctx: BridgeContext,
  hits: BackendResponse<'items_search'>['hits'],
): Promise<Map<number, BackendResponse<'items_get'>>> {
  const ids = [...new Set(hits.flatMap((h) => h.equivalents.map((e) => e.id)))];
  const items = await Promise.all(ids.map((id) => send(ctx.backend, 'items_get', { id })));
  return new Map(items.map((i) => [i.id, i]));
}

/** The session the bridge acts in: the business date and the signed-in user. */
async function session(ctx: BridgeContext) {
  return send(ctx.backend, 'auth_session', NONE);
}

/** Most items one stock list asks for: the backend item search returns at most 200. */
const STOCK_LIST_LIMIT = 200;

function supplierRequired(): ApiFault {
  return fieldFault('supplier_id', purchasing.NO_SUPPLIER_MESSAGE);
}

/**
 * The backend GRN id of a UI draft. A draft that has no supplier yet has no backend draft (null).
 * The first call that has a supplier creates it under the draft's own request id; later calls repeat
 * that create, which the backend answers with the stored GRN, so the id is stable.
 */
async function grnIdFor(ctx: BridgeContext, draft: GrnDraft): Promise<number | null> {
  const ref = purchasing.parseDraftId(draft.draft_id);
  if (ref === null) throw fieldFault('draft_id', 'The GRN draft is not known to the server.');
  if (ref.kind === 'backend') return ref.id;
  if (draft.supplier_id === null) return null;
  const created = await send(
    ctx.backend,
    'grn_new_draft',
    purchasing.newDraftToBackend(ref.requestId, draft.supplier_id, draft.business_date),
  );
  return created.id;
}

/** Replaces the backend draft with the UI draft (the backend keeps one draft per GRN). */
function saveDraft(
  ctx: BridgeContext,
  draft: GrnDraft,
  grnId: number,
  supplierId: number,
): Promise<BackendResponse<'grn_get'>> {
  return send(
    ctx.backend,
    'grn_save_draft',
    purchasing.saveRequestFromDraft(draft, grnId, supplierId),
  );
}

/** The active bank with this name. A name that is blank is no bank (undefined); one not in the list is refused. */
function bankIdFor(banks: RefEntry[], name: string): number | undefined {
  const trimmed = name.trim();
  if (trimmed === '') return undefined;
  const found = activeByName(banks, trimmed);
  if (!found) throw fieldFault('tenders', `The bank "${trimmed}" is not in the active list.`);
  return found.id ?? undefined;
}

/** The backend tenders of a sales draft. Cheque banks are looked up once, and only when there is a cheque. */
async function salesTenders(ctx: BridgeContext, tenders: Tender[]) {
  const banks = tenders.some((t) => t.cheque) ? await refEntries(ctx, 'BANK') : [];
  return tenders.map((t) =>
    sales.tenderToBackend(t, t.cheque ? bankIdFor(banks, t.cheque.bank) : undefined),
  );
}

/** The last call that writes each invoice draft, per backend. */
const invoiceQueues = new WeakMap<Transport, Map<string, Promise<unknown>>>();

/**
 * Runs the calls that write one invoice draft one after another, in the order they were asked for.
 * Save, validate and post each make several backend calls on the one stored draft; overlapping calls
 * could store an older draft last and answer with totals of another state of the invoice.
 */
function inInvoiceOrder<T>(ctx: BridgeContext, draftId: string, job: () => Promise<T>): Promise<T> {
  const queues = invoiceQueues.get(ctx.backend) ?? new Map<string, Promise<unknown>>();
  invoiceQueues.set(ctx.backend, queues);
  const run = (queues.get(draftId) ?? Promise.resolve()).then(job);
  const settled = run
    .catch(() => undefined) // The caller gets the failure; the next call still runs.
    .then(() => {
      if (queues.get(draftId) === settled) queues.delete(draftId);
    });
  queues.set(draftId, settled);
  return run;
}

/** Saves a UI invoice draft to its backend draft (the backend keeps one draft per invoice). */
async function saveInvoiceDraft(ctx: BridgeContext, draft: InvoiceDraft) {
  return send(ctx.backend, 'sales_invoice_save_draft', {
    invoice_id: sales.invoiceIdOf(draft.draft_id),
    header: sales.headerToBackend(draft),
    lines: draft.lines.map(sales.lineToBackend),
    tenders: await salesTenders(ctx, draft.tenders),
  });
}

/**
 * A count's scope with the category and make names resolved to ids. A name that is not in the list is
 * refused: a filter that matched nothing would otherwise count the whole shop.
 */
async function countScopeToBackend(ctx: BridgeContext, scope: CountScopeInput) {
  const [categories, makes] = await Promise.all([
    scope.category?.trim() ? refEntries(ctx, 'CATEGORY') : Promise.resolve([]),
    scope.make?.trim() ? refEntries(ctx, 'MAKE') : Promise.resolve([]),
  ]);
  const categoryId = nameId(categories, scope.category);
  const makeId = nameId(makes, scope.make);
  if (categoryId === null) {
    throw fieldFault('category', `The category "${scope.category ?? ''}" is not in the list.`);
  }
  if (makeId === null)
    throw fieldFault('make', `The make "${scope.make ?? ''}" is not in the list.`);
  return stockCounts.scopeToBackend(scope, categoryId, makeId);
}

/**
 * Deposits one or more held cheques (F11-FR-004): a draft deposit, then its post. A cheque dated after
 * the deposit day needs the early-deposit approval (F11-BR-001); the backend binds that approval to the
 * deposit, so the draft is made first and the refusal names it (`deposit_id`). The retry sends that id
 * back with the token and posts the same draft, so a refused approval never makes a second deposit.
 */
async function depositCheques(ctx: BridgeContext, req: ChequeActionRequest) {
  const ids = [...new Set(req.cheque_ids?.length ? req.cheque_ids : [req.cheque_id])];
  let depositId = req.deposit_id;
  if (depositId === undefined) {
    if (req.bank_account_id === undefined) {
      throw fieldFault('bank_account_id', 'Choose the bank account to deposit to.');
    }
    const depositDate = req.business_date ?? (await session(ctx)).business_date;
    const details = await Promise.all(
      ids.map((id) => send(ctx.backend, 'cheque_get', { cheque_id: id })),
    );
    const early = recv.earlyChequeIds(
      depositDate,
      details.map((d) => d.cheque),
    );
    const created = await send(
      ctx.backend,
      'bank_deposit_create',
      recv.depositCreateToBackend({
        // Open until the deposit is posted: a retry finds the same draft, not a second one.
        clientRequestId: ctx.ids.idFor('deposit', [req.bank_account_id, req.business_date, ids]),
        bankAccountId: req.bank_account_id,
        ...(req.business_date !== undefined ? { depositDate: req.business_date } : {}),
        chequeIds: ids,
      }),
    );
    depositId = created.deposit.id;
    if (early.length > 0 && req.approval_token === undefined) {
      throw bridgeFault(
        'APPROVAL_REQUIRED',
        "A cheque is dated after the deposit day. A supervisor's approval is needed to deposit it.",
        {
          action: 'cheques.deposit.early',
          entity_type: 'bank_deposit',
          entity_id: depositId,
          deposit_id: depositId,
          cheque_ids: early,
        },
      );
    }
  }
  const posted = await send(
    ctx.backend,
    'bank_deposit_post',
    recv.depositPostToBackend(depositId, req.approval_token),
  );
  ctx.ids.done('deposit');
  return recv.chequeFromDeposit(posted, req.cheque_id);
}

/** A stored invoice that is posted or voided. A draft is not an invoice yet: the lookup refuses it. */
async function postedInvoice(ctx: BridgeContext, id: number) {
  const inv = await send(ctx.backend, 'sales_invoice_get', { invoice_id: id });
  if (inv.status === 'DRAFT') {
    throw bridgeFault('NOT_FOUND', `Invoice ${id} is still a draft; it has no number yet.`);
  }
  return inv;
}

/** Unit of each item (a sales return line has none of its own). Each item is read once. */
async function unitsFor(ctx: BridgeContext, itemIds: number[]): Promise<Map<number, string>> {
  const ids = [...new Set(itemIds)];
  const items = await Promise.all(ids.map((id) => send(ctx.backend, 'items_get', { id })));
  return new Map(items.map((i) => [i.id, i.unit]));
}

/** The backend return id of a UI return draft. Only a return started from an invoice has one. */
function returnIdOf(draft: SalesReturnDraft): number {
  if (draft.return_id === null) {
    throw fieldFault(
      'return_id',
      'The return is not known to the server. Start it from an invoice.',
    );
  }
  return draft.return_id;
}

/** The backend cheque tenders of a receipt. Cheque banks are looked up once, and only when there is a cheque. */
async function receiptTenders(ctx: BridgeContext, tenders: ReceiptTenderInput[]) {
  const banks = tenders.some((t) => t.cheque) ? await refEntries(ctx, 'BANK') : [];
  return tenders.map((t) =>
    recv.receiptTenderToBackend(t, t.cheque ? bankIdFor(banks, t.cheque.bank) : undefined),
  );
}

/** Most GRNs one supplier read lists: enough to link the open rows and the ledger lines to their GRNs. */
const GRN_LINK_LIMIT = 500;

/** The backend label template and job of a label sheet, and the sheet built from them. */
type LabelTemplate = BackendResponse<'label_templates_list'>['templates'][number];

/**
 * The backend job a sheet's source makes. A preview makes one per source and template (its request
 * id replays it); a print makes a job of its own. The item sources keep the item's own lines.
 */
async function labelJobFor(
  ctx: BridgeContext,
  source: LabelSource,
  templateId: number,
  requestId: string,
): Promise<BackendResponse<'labels_job_from_grn'>> {
  switch (source.kind) {
    case 'GRN':
      return send(ctx.backend, 'labels_job_from_grn', {
        client_request_id: requestId,
        grn_id: source.id,
        template_id: templateId,
      });
    case 'STOCK_COUNT':
      return send(ctx.backend, 'labels_job_from_count', {
        client_request_id: requestId,
        count_id: source.id,
        template_id: templateId,
      });
    case 'PRICE_CHANGE':
      return send(ctx.backend, 'labels_job_from_price_change', {
        client_request_id: requestId,
        template_id: templateId,
        from: source.from,
        to: source.to,
      });
    case 'ITEM':
      return send(ctx.backend, 'labels_job_from_items', {
        client_request_id: requestId,
        template_id: templateId,
        items: [{ item_id: source.id, qty: source.qty }],
      });
  }
}

/** The source as people name it on the sheet (a GRN and its supplier, a count, a period, an item code). */
async function sourceLabel(ctx: BridgeContext, source: LabelSource): Promise<string> {
  switch (source.kind) {
    case 'GRN': {
      const grn = await send(ctx.backend, 'grn_get', { grn_id: source.id });
      return `${grn.number ?? ''} · ${grn.supplier_name}`;
    }
    case 'STOCK_COUNT': {
      const count = await send(ctx.backend, 'stock_count_get', { count_id: source.id });
      return labels.countLabel({ id: count.count.id, number: count.count.number });
    }
    case 'PRICE_CHANGE':
      return labels.periodLabel(source.from, source.to);
    case 'ITEM': {
      const item = await send(ctx.backend, 'items_get', { id: source.id });
      return item.code;
    }
  }
}

async function labelSheet(
  ctx: BridgeContext,
  source: LabelSource,
  job: BackendResponse<'labels_job_from_grn'>,
  template: LabelTemplate,
  startPosition: number,
) {
  const start = startPosition > 0 ? startPosition : undefined;
  const [render, label, labelLines] = await Promise.all([
    send(ctx.backend, 'labels_preview', {
      job_id: job.id,
      ...(start !== undefined ? { start_position: start } : {}),
    }),
    sourceLabel(ctx, source),
    Promise.all(
      job.lines.map(async (line) =>
        labels.labelItemFromBackend(
          line,
          await send(ctx.backend, 'items_get', { id: line.item_id }),
        ),
      ),
    ),
  ]);
  return labels.labelSheetFromBackend({
    template: labels.labelTemplateFromBackend(template),
    source,
    sourceLabel: label,
    labels: labelLines,
    render,
  });
}

/** The number a print preview shows with its document: a GRN or a sales invoice (a draft has none yet). */
async function documentNumber(ctx: BridgeContext, doc: PrintDocType, id: number): Promise<string> {
  if (doc === 'GRN') return (await send(ctx.backend, 'grn_get', { grn_id: id })).number ?? '';
  if (doc === 'SALES_INVOICE') {
    return (await send(ctx.backend, 'sales_invoice_get', { invoice_id: id })).number ?? '';
  }
  if (doc === 'GL_VOUCHER' || doc === 'GL_JOURNAL') return `#${id}`;
  return '';
}

/**
 * Commands the bridge translates to the real backend. Each entry is one UI command.
 */
export const MAPPED = {
  ...directRoutes(),
  // F01 — first run (Public: no session yet). The backend answers setup_required while no Owner exists.
  app_status: route('app_status', (ctx) => send(ctx.backend, 'app_status', NONE)),
  auth_setup_owner: route('auth_setup_owner', async (ctx, req) => {
    ctx.refs.clear();
    const res = await send(ctx.backend, 'auth_setup_owner', {
      code: req.code,
      full_name: req.full_name,
      password: req.password,
      pin: req.pin,
    });
    return { recovery_code: res.recovery_code, session: res.session };
  }),

  // F01 — session and login
  auth_login: route('auth_login', async (ctx, req) => {
    ctx.refs.clear();
    const s = await send(ctx.backend, 'auth_login', {
      user_code: req.user_code,
      secret: req.secret,
    });
    return admin.sessionFromBackend(s);
  }),
  auth_logout: route('auth_logout', async (ctx) => {
    await send(ctx.backend, 'auth_logout', NONE);
    ctx.refs.clear();
    return null;
  }),
  auth_session: route('auth_session', async (ctx) =>
    admin.sessionFromBackend(await send(ctx.backend, 'auth_session', NONE)),
  ),
  auth_approve: route('auth_approve', async (ctx, req) => {
    const res = await send(ctx.backend, 'auth_approve', { ...req });
    return {
      approval_token: res.approval_token,
      approver_name: res.approver_name,
      expires_at: res.expires_at,
    };
  }),

  // F01 — users and roles
  users_list: route('users_list', async (ctx) => {
    const res = await send(ctx.backend, 'users_list', { include_inactive: true });
    return res.users.map(admin.userFromBackend);
  }),
  users_create: route('users_create', async (ctx, req) =>
    admin.userFromBackend(
      await send(ctx.backend, 'users_create', admin.usersCreateToBackend(req, ctx.newId)),
    ),
  ),
  users_update: route('users_update', async (ctx, req) =>
    admin.userFromBackend(await send(ctx.backend, 'users_update', admin.usersUpdateToBackend(req))),
  ),
  users_deactivate: route('users_deactivate', async (ctx, req) =>
    admin.userFromBackend(await send(ctx.backend, 'users_deactivate', { id: req.id })),
  ),
  users_reset_secret: route('users_reset_secret', async (ctx, req) => {
    await send(ctx.backend, 'users_reset_secret', admin.resetSecretToBackend(req));
    return null;
  }),
  roles_list: route('roles_list', async (ctx) => {
    const res = await send(ctx.backend, 'roles_list', NONE);
    return res.roles.map(admin.roleFromBackend);
  }),
  roles_update: route('roles_update', async (ctx, req) =>
    admin.roleFromBackend(await send(ctx.backend, 'roles_update', admin.roleUpdateToBackend(req))),
  ),
  permissions_catalogue: route('permissions_catalogue', async (ctx) => {
    const res = await send(ctx.backend, 'permissions_catalogue', NONE);
    return res.permissions.map(admin.permissionFromBackend);
  }),

  // F02 — company, settings, number series, printers
  company_get: route('company_get', async (ctx) =>
    admin.companyFromBackend(await send(ctx.backend, 'company_get', NONE)),
  ),
  company_update: route('company_update', async (ctx, req) =>
    admin.companyFromBackend(await send(ctx.backend, 'company_update', { ...req })),
  ),
  settings_get_all: route('settings_get_all', async (ctx) => {
    const res = await send(ctx.backend, 'settings_get_all', NONE);
    return res.settings.map(admin.settingFromBackend);
  }),
  settings_update: route('settings_update', async (ctx, req) => {
    const res = await send(ctx.backend, 'settings_update', { values: req.values });
    return res.settings.map(admin.settingFromBackend);
  }),
  number_series_list: route('number_series_list', async (ctx) => {
    const res = await send(ctx.backend, 'number_series_list', NONE);
    return res.series.map(admin.numberSeriesFromBackend);
  }),
  number_series_update: route('number_series_update', async (ctx, req) =>
    admin.numberSeriesFromBackend(
      await send(ctx.backend, 'number_series_update', admin.numberSeriesUpdateToBackend(req)),
    ),
  ),
  printer_profiles_list: route('printer_profiles_list', async (ctx) => {
    const res = await send(ctx.backend, 'printer_profiles_list', NONE);
    return res.profiles.map(admin.printerProfileFromBackend);
  }),

  // F21 — audit
  audit_search: route('audit_search', async (ctx, req) =>
    admin.auditPageFromBackend(
      await send(ctx.backend, 'audit_search', admin.auditSearchToBackend(req)),
    ),
  ),

  // F03 — reference lists (the UI gets one composite; the backend returns one kind per call)
  refdata_list: route('refdata_list', async (ctx) => {
    const [makes, categories, vehicleBrands, vehicleModels, banks, units] = await Promise.all([
      refEntries(ctx, 'MAKE'),
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'VEHICLE_BRAND'),
      refEntries(ctx, 'VEHICLE_MODEL'),
      refEntries(ctx, 'BANK'),
      refEntries(ctx, 'UNIT'),
    ]);
    return master.refDataFromEntries({
      makes,
      categories,
      vehicleBrands,
      vehicleModels,
      banks,
      units,
    });
  }),

  // F03 — maintenance. Lists are read fresh; every write drops the cached pick-lists (F03-FR-009).
  refdata_entries: route('refdata_entries', async (ctx, req) => {
    const res = await send(ctx.backend, 'refdata_list', {
      kind: req.kind,
      include_inactive: true,
    });
    return res.entries.map(master.refEntryFromBackend);
  }),
  refdata_create: route('refdata_create', async (ctx, req) => {
    const entry = await send(ctx.backend, 'refdata_create', req);
    ctx.refs.clear();
    return master.refEntryFromBackend(entry);
  }),
  refdata_update: route('refdata_update', async (ctx, req) => {
    const entry = await send(ctx.backend, 'refdata_update', {
      kind: req.kind,
      key: refKey(req.kind, req.id, req.code),
      fields: req.fields,
      ...(req.row_version !== undefined ? { row_version: req.row_version } : {}),
    });
    ctx.refs.clear();
    return master.refEntryFromBackend(entry);
  }),
  refdata_deactivate: route('refdata_deactivate', async (ctx, req) => {
    const entry = await send(ctx.backend, 'refdata_deactivate', {
      kind: req.kind,
      key: refKey(req.kind, req.id, req.code),
    });
    ctx.refs.clear();
    return master.refEntryFromBackend(entry);
  }),
  refdata_reactivate: route('refdata_reactivate', async (ctx, req) => {
    const entry = await send(ctx.backend, 'refdata_reactivate', {
      kind: req.kind,
      key: refKey(req.kind, req.id, req.code),
    });
    ctx.refs.clear();
    return master.refEntryFromBackend(entry);
  }),
  refdata_delete: route('refdata_delete', async (ctx, req) => {
    await send(ctx.backend, 'refdata_delete', {
      kind: req.kind,
      key: refKey(req.kind, req.id, req.code),
    });
    ctx.refs.clear();
    return null;
  }),
  refdata_merge: route('refdata_merge', async (ctx, req) => {
    const res = await send(ctx.backend, 'refdata_merge', {
      kind: req.kind,
      source: refKey(req.kind, req.source_id, req.source_code),
      target: refKey(req.kind, req.target_id, req.target_code),
    });
    ctx.refs.clear();
    return { ...res, target: master.refEntryFromBackend(res.target) };
  }),
  refdata_usage: route('refdata_usage', async (ctx, req) =>
    send(ctx.backend, 'refdata_usage', { kind: req.kind, key: refKey(req.kind, req.id, req.code) }),
  ),

  // F04 — items
  items_search: route('items_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'items_search', master.itemsSearchToBackend(req));
    const equivalents = await equivalentItems(ctx, res.hits);
    return res.hits.map((h) => master.searchHitFromBackend(h, equivalents));
  }),
  items_get: route('items_get', async (ctx, req) => {
    const item = await send(ctx.backend, 'items_get', { id: req.id });
    return master.itemFromBackend(item, await unitAllowsDecimals(ctx, item.unit));
  }),
  items_card: route('items_card', async (ctx, req) => {
    const card = await send(ctx.backend, 'items_card', { id: req.id });
    return master.itemCardFromBackend(card, await unitAllowsDecimals(ctx, card.item.unit));
  }),
  items_create: route('items_create', async (ctx, req) => {
    const res = await send(ctx.backend, 'items_create', master.itemCreateToBackend(req));
    return master.itemFromBackend(res.item, await unitAllowsDecimals(ctx, res.item.unit));
  }),
  items_update: route('items_update', async (ctx, req) => {
    const res = await send(ctx.backend, 'items_update', master.itemUpdateToBackend(req));
    let item = res.item;
    // The backend deactivates through its own command. `is_active: true` is ignored: the backend
    // has no reactivation yet, and the reply shows the item's real state.
    if (req.is_active === false && item.is_active) {
      item = await send(ctx.backend, 'items_deactivate', { id: item.id });
    }
    return master.itemFromBackend(item, await unitAllowsDecimals(ctx, item.unit));
  }),
  items_suggest_code: route('items_suggest_code', async (ctx, req) => {
    const categoryId = nameId(await refEntries(ctx, 'CATEGORY'), req.category, true);
    if (categoryId === null || categoryId === undefined) {
      throw fieldFault(
        'category',
        `The category "${req.category ?? ''}" is not in the active list.`,
      );
    }
    let vehicleModelId: number | undefined;
    if (req.model !== undefined && req.model.trim() !== '') {
      const id = nameId(await refEntries(ctx, 'VEHICLE_MODEL'), req.model);
      if (id === null || id === undefined)
        throw fieldFault('model', `The model "${req.model}" is not in the list.`);
      vehicleModelId = id;
    }
    const res = await send(ctx.backend, 'items_suggest_code', {
      category_id: categoryId,
      vehicle_type: req.type_letter ?? 'G',
      ...(vehicleModelId !== undefined ? { vehicle_model_id: vehicleModelId } : {}),
    });
    return { code: res.code };
  }),

  // F10 — customers
  customers_search: route('customers_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'customers_search', {
      ...(req.query.trim() !== '' ? { query: req.query.trim() } : {}),
      ...(req.group !== undefined ? { group: req.group } : {}),
      ...(req.limit !== undefined ? { limit: req.limit } : {}),
      include_inactive: false,
    });
    return res.customers.map(master.customerFromBackend);
  }),
  customers_get: route('customers_get', async (ctx, req) =>
    master.customerFromBackend(await send(ctx.backend, 'customers_get', { id: req.id })),
  ),
  customers_create: route('customers_create', async (ctx, req) => {
    const res = await send(
      ctx.backend,
      'customers_create',
      master.customerCreateToBackend(req, ctx.newId),
    );
    return master.customerFromBackend(res.customer);
  }),
  customers_update: route('customers_update', async (ctx, req) => {
    const res = await send(ctx.backend, 'customers_update', master.customerUpdateToBackend(req));
    return master.customerFromBackend(res.customer);
  }),
  // The card's balances, credit and documents come from `customers_card`; its open items and
  // ledger come from the receivables reads, which carry the document types the card shows.
  customers_card: route('customers_card', async (ctx, req) => {
    const [card, open, ledger] = await Promise.all([
      send(ctx.backend, 'customers_card', { id: req.id }),
      send(ctx.backend, 'ar_open_items', { customer_id: req.id }),
      send(ctx.backend, 'ar_ledger', { customer_id: req.id }),
    ]);
    return master.customerCardFromBackend(card, {
      openItems: open.items.map((i) => recv.openItemFromBackend(i, req.id)),
      ledger: recv.ledgerFromBackend(req.id, ledger.opening_balance, ledger.lines),
    });
  }),
  // F10-FR-030 customer credit and debit notes, and F10-FR-031 the bulk write-off.
  customer_note_post: route('customer_note_post', async (ctx, req) => {
    const res = await send(ctx.backend, 'customer_note_post', recv.customerNoteToBackend(req));
    return { note: recv.customerNoteFromBackend(res.note) };
  }),
  ar_write_off: route('ar_write_off', async (ctx, req) =>
    recv.writeOffFromBackend(await send(ctx.backend, 'ar_write_off', recv.writeOffToBackend(req))),
  ),

  // F12 — suppliers
  suppliers_search: route('suppliers_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'suppliers_search', {
      ...(req.query.trim() !== '' ? { query: req.query.trim() } : {}),
      ...(req.limit !== undefined ? { limit: req.limit } : {}),
      include_inactive: false,
    });
    return res.suppliers.map(master.supplierFromBackend);
  }),
  suppliers_get: route('suppliers_get', async (ctx, req) =>
    master.supplierFromBackend(await send(ctx.backend, 'suppliers_get', { id: req.id })),
  ),
  suppliers_tax_status_set: route('suppliers_tax_status_set', async (ctx, req) =>
    master.supplierFromBackend(await send(ctx.backend, 'suppliers_tax_status_set', req)),
  ),
  suppliers_card: route('suppliers_card', async (ctx, req) => {
    // The card's payables come from the backend payables reads (F12): open items, ledger, ageing
    // (overdue), and the supplier's posted GRNs (the rows that open a GRN link to them).
    const [card, open, ledger, ageing, grns] = await Promise.all([
      send(ctx.backend, 'suppliers_card', { id: req.id }),
      send(ctx.backend, 'ap_open_items', { supplier_id: req.id }),
      send(ctx.backend, 'ap_ledger', { supplier_id: req.id }),
      send(ctx.backend, 'ap_ageing', {}),
      send(ctx.backend, 'grn_search', {
        supplier_id: req.id,
        status: 'POSTED',
        limit: GRN_LINK_LIMIT,
      }),
    ]);
    return {
      ...master.supplierCardFromBackend(card),
      ...payables.supplierCardPayables({
        asOf: ageing.as_of,
        openItems: open.items,
        ledger,
        ageingRow: ageing.rows.find((r) => r.supplier_id === req.id),
        grns: grns.rows,
      }),
    };
  }),
  // F12-FR-030/031 supplier credit and debit notes (SCN-, SDN-).
  supplier_note_post: route('supplier_note_post', async (ctx, req) => {
    const res = await send(ctx.backend, 'supplier_note_post', payables.supplierNoteToBackend(req));
    return { note: payables.supplierNoteFromBackend(res.note) };
  }),
  // The supplier ledger: the backend lines with the running balance; the dates filter them.
  ap_ledger: route('ap_ledger', async (ctx, req) => {
    const [ledger, grns] = await Promise.all([
      send(ctx.backend, 'ap_ledger', { supplier_id: req.supplier_id }),
      send(ctx.backend, 'grn_search', {
        supplier_id: req.supplier_id,
        status: 'POSTED',
        limit: GRN_LINK_LIMIT,
      }),
    ]);
    return payables.apLedgerFromBackend(ledger, {
      docIds: payables.grnIdsByNumber(grns.rows),
      ...(req.from !== undefined ? { from: req.from } : {}),
      ...(req.to !== undefined ? { to: req.to } : {}),
    });
  }),

  // F15 — mechanics. The overview's commission figures come from each mechanic's card. The card
  // also loads the commission statement, which carries the entries the card lists.
  mechanics_list: route('mechanics_list', async (ctx) => {
    const res = await send(ctx.backend, 'mechanics_search', { include_inactive: false });
    return res.mechanics.map(master.mechanicFromBackend);
  }),
  mechanics_create: route('mechanics_create', async (ctx, req) =>
    master.mechanicFromBackend(await send(ctx.backend, 'mechanics_create', req)),
  ),
  mechanics_overview: route('mechanics_overview', async (ctx) => {
    const list = await send(ctx.backend, 'mechanics_search', { include_inactive: false });
    const cards = await Promise.all(
      list.mechanics.map((m) => send(ctx.backend, 'mechanics_card', { id: m.id })),
    );
    return cards.map(master.mechanicSummaryFromCard);
  }),
  mechanics_card: route('mechanics_card', async (ctx, req) => {
    const [card, statement] = await Promise.all([
      send(ctx.backend, 'mechanics_card', { id: req.id }),
      send(ctx.backend, 'commission_statement', { mechanic_id: req.id }),
    ]);
    return master.mechanicCardFromBackend(card, statement);
  }),
  mechanics_tier_settle: route('mechanics_tier_settle', async (ctx, req) =>
    master.settlementFromBackend(
      await ctx.ids.send('tier_settle', req, (id) =>
        send(ctx.backend, 'commission_tier_settle', {
          client_request_id: id,
          mechanic_id: req.mechanic_id,
          month: req.month,
        }),
      ),
    ),
  ),
  mechanics_pay: route('mechanics_pay', async (ctx, req) =>
    master.paymentFromBackend(
      await ctx.ids.send('mechanics_pay', req, (id) =>
        send(ctx.backend, 'commission_payment_post', {
          client_request_id: id,
          mechanic_id: req.mechanic_id,
          method: req.method,
          // Every payable entry of the mechanic is paid; the account is the one the method needs.
          ...(req.cash_account_id !== null ? { cash_account_id: req.cash_account_id } : {}),
          ...(req.bank_account_id !== null ? { bank_account_id: req.bank_account_id } : {}),
        }),
      ),
    ),
  ),
  mechanics_payment_reverse: route('mechanics_payment_reverse', async (ctx, req) =>
    master.paymentFromBackend(
      await ctx.ids.send('mechanics_payment_reverse', req, (id) =>
        send(ctx.backend, 'commission_payment_reverse', {
          client_request_id: id,
          payment_id: req.payment_id,
          reason: req.reason,
        }),
      ),
    ),
  ),

  // F05 — stock. The backend answers with item ids and balances; names, units and reorder levels come
  // from each item record. The item search is the only list lookup, so it caps the list (STOCK_LIST_LIMIT).
  stock_on_hand: route('stock_on_hand', async (ctx, req) => {
    const [categories, makes] = await Promise.all([
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'MAKE'),
    ]);
    const categoryId = nameId(categories, req.category);
    const makeId = nameId(makes, req.make);
    // A filter name that matches nothing: no item can match, so no call.
    if (categoryId === null || makeId === null) return [];
    const query = req.query?.trim() ?? '';
    const search = await send(ctx.backend, 'items_search', {
      ...(query !== '' ? { query } : {}),
      ...(categoryId !== undefined ? { category_id: categoryId } : {}),
      ...(makeId !== undefined ? { make_id: makeId } : {}),
      limit: STOCK_LIST_LIMIT,
    });
    if (search.hits.length === 0) return [];
    const balances = await send(ctx.backend, 'stock_on_hand', {
      item_ids: search.hits.map((h) => h.id),
    });
    const rows = await Promise.all(
      balances.on_hand.map(async (b) =>
        stock.onHandRowFromBackend(await send(ctx.backend, 'items_get', { id: b.item_id }), b),
      ),
    );
    return req.low_only ? rows.filter((r) => r.below_reorder || r.negative) : rows;
  }),
  stock_history: route('stock_history', async (ctx, req) => {
    const h = await send(ctx.backend, 'stock_history', {
      item_id: req.item_id,
      ...(req.from ? { from: req.from } : {}),
      ...(req.to ? { to: req.to } : {}),
    });
    // A GRN movement shows its GRN number (the screen opens the GRN by it).
    const grnIds = new Set<number>();
    for (const l of h.lines) {
      if (l.source_type === 'GRN' && l.source_id !== null) grnIds.add(l.source_id);
    }
    const numbers = new Map<number, string>();
    await Promise.all(
      [...grnIds].map(async (id) => {
        const grn = await send(ctx.backend, 'grn_get', { grn_id: id });
        numbers.set(id, grn.number ?? '');
      }),
    );
    return stock.historyFromBackend(h, numbers);
  }),
  stock_valuation: route('stock_valuation', async (ctx, req) => {
    const [categories, makes] = await Promise.all([
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'MAKE'),
    ]);
    const categoryId = nameId(categories, req.category);
    const makeId = nameId(makes, req.make);
    if (categoryId === null || makeId === null) {
      // A filter name that matches nothing: an empty valuation, dated as asked or today.
      const asOf = req.as_of ?? (await session(ctx)).business_date;
      return { as_of: asOf, rows: [], total_qty: 0 };
    }
    const v = await send(ctx.backend, 'stock_valuation', {
      ...(req.as_of ? { as_of: req.as_of } : {}),
      ...(categoryId !== undefined ? { category_id: categoryId } : {}),
      ...(makeId !== undefined ? { make_id: makeId } : {}),
      include_zero: false,
    });
    const rows = await Promise.all(
      v.items.map(async (row) =>
        stock.valuationRowFromBackend(
          row,
          await send(ctx.backend, 'items_get', { id: row.item_id }),
        ),
      ),
    );
    return stock.valuationFromBackend(v, rows);
  }),

  // F13 — purchasing (GRN). The draft lives in the UI until it has a supplier; from then on the
  // backend keeps it (see grnIdFor). Validation and posting save the UI draft first, because the
  // backend checks and posts the stored draft.
  grn_new_draft: route('grn_new_draft', async (ctx, req) => {
    const requestId = req.client_request_id?.trim() || ctx.newId();
    const { business_date } = await session(ctx);
    return purchasing.newLocalDraft(requestId, business_date);
  }),
  grn_save_draft: route('grn_save_draft', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) throw supplierRequired();
    const [saved, me] = await Promise.all([saveDraft(ctx, draft, grnId, supplierId), session(ctx)]);
    return purchasing.savedDraftFromBackend(
      saved,
      me.user,
      draft.draft_id,
      new Date().toISOString(),
    );
  }),
  grn_calculate_line: route('grn_calculate_line', async (ctx, req) => {
    // The item's current selling price is the base of the price-change figure; the UI sends its id.
    const current =
      req.item_id === undefined
        ? undefined
        : (await send(ctx.backend, 'items_get', { id: req.item_id })).selling_price;
    const res = await send(ctx.backend, 'grn_calculate_line', {
      supplier_price: req.supplier_price,
      discount_bp: req.discount_bp,
      margin_bp: req.margin_bp,
      ...(current !== undefined ? { current_selling_price: current } : {}),
    });
    return { unit_cost: res.unit_cost, selling_price: res.selling_price, margin_bp: res.margin_bp };
  }),
  grn_validate: route('grn_validate', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) return purchasing.noSupplierValidation(draft);
    const saved = await saveDraft(ctx, draft, grnId, supplierId);
    const res = await send(ctx.backend, 'grn_validate', { grn_id: grnId });
    return purchasing.validateFromBackend(saved, res);
  }),
  grn_post: route('grn_post', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) throw supplierRequired();
    // A draft that is already posted (a retry after a lost reply) is not saved again: the same request
    // id then gets the stored result from the backend. Warnings are never acknowledged here; the
    // screen sends the keys the user confirmed.
    const current = await send(ctx.backend, 'grn_get', { grn_id: grnId });
    if (current.status === 'DRAFT') await saveDraft(ctx, draft, grnId, supplierId);
    const res = await send(ctx.backend, 'grn_post', {
      client_request_id: req.client_request_id,
      grn_id: grnId,
      acknowledged_warnings: req.acknowledged_warnings,
    });
    return purchasing.grnFromBackend(res.grn);
  }),
  grn_get: route('grn_get', async (ctx, req) => {
    if (req.id !== undefined) {
      return purchasing.grnFromBackend(await send(ctx.backend, 'grn_get', { grn_id: req.id }));
    }
    const number = req.number?.trim() ?? '';
    if (number === '') throw fieldFault('id', 'Give the GRN id or its number.');
    // The backend has no lookup by number: search by it and take the exact match.
    const found = await send(ctx.backend, 'grn_search', { query: number, limit: 50 });
    const hit = found.rows.find((r) => r.number === number);
    if (!hit) throw bridgeFault('NOT_FOUND', `No GRN is numbered ${number}.`);
    return purchasing.grnFromBackend(await send(ctx.backend, 'grn_get', { grn_id: hit.id }));
  }),
  grn_search: route('grn_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'grn_search', purchasing.searchToBackend(req));
    // A draft row carries its full draft, so the list can resume it.
    return Promise.all(
      res.rows.map(async (row) => {
        if (row.status !== 'DRAFT') return purchasing.listRowFromBackend(row);
        const draft = await send(ctx.backend, 'grn_get', { grn_id: row.id });
        return purchasing.listRowFromBackend(row, purchasing.grnDraftFromBackend(draft));
      }),
    );
  }),
  grn_print: route('grn_print', async (ctx, req) => {
    const [doc, grn] = await Promise.all([
      send(ctx.backend, 'grn_print', { grn_id: req.grn_id }),
      send(ctx.backend, 'grn_get', { grn_id: req.grn_id }),
    ]);
    return purchasing.printPreviewFromBackend(
      doc,
      req.grn_id,
      grn.number ?? '',
      req.kind ?? 'DOT_MATRIX',
    );
  }),

  // F06 — counter sales. A draft is a backend invoice (`inv-<id>`); the UI sends the whole draft on
  // every call, so save, validate and post write it first. Warnings are never acknowledged here: the
  // screen sends the keys the user confirmed, and the backend refuses the post without them.
  sales_invoice_new_draft: route('sales_invoice_new_draft', async (ctx, req) => {
    const res = await send(ctx.backend, 'sales_invoice_new_draft', {
      client_request_id: req.client_request_id?.trim() || ctx.newId(),
    });
    return sales.draftFromBackend(res);
  }),
  sales_invoice_save_draft: route('sales_invoice_save_draft', (ctx, req) =>
    inInvoiceOrder(ctx, req.draft.draft_id, async () => {
      const saved = await saveInvoiceDraft(ctx, req.draft);
      return sales.savedDraftFromBackend(saved, new Date().toISOString());
    }),
  ),
  sales_invoice_list_drafts: route('sales_invoice_list_drafts', async (ctx) => {
    const { drafts } = await send(ctx.backend, 'sales_invoice_list_drafts', NONE);
    const now = new Date().toISOString();
    return Promise.all(
      drafts.map(async (row) =>
        sales.savedDraftFromBackend(
          await send(ctx.backend, 'sales_invoice_get', { invoice_id: row.id }),
          now,
        ),
      ),
    );
  }),
  sales_invoice_validate: route('sales_invoice_validate', (ctx, req) =>
    inInvoiceOrder(ctx, req.draft.draft_id, async () => {
      const saved = await saveInvoiceDraft(ctx, req.draft);
      const res = await send(ctx.backend, 'sales_invoice_validate', { invoice_id: saved.id });
      return sales.validateResult(saved, res);
    }),
  ),
  sales_invoice_post: route('sales_invoice_post', (ctx, req) =>
    inInvoiceOrder(ctx, req.draft.draft_id, async () => {
      const { draft } = req;
      const id = sales.invoiceIdOf(draft.draft_id);
      const current = await send(ctx.backend, 'sales_invoice_get', { invoice_id: id });
      // A draft is saved and validated first, so the approval token can be given to the one rule the
      // backend reports. A posted invoice (a retry after a lost reply) is not saved again: the same
      // request id gets the stored result from the backend.
      let approvals: Partial<
        Record<'price_approval_token' | 'discount_approval_token' | 'stock_approval_token', string>
      > = {};
      if (current.status === 'DRAFT') {
        await saveInvoiceDraft(ctx, draft);
        if (req.approval_token) {
          const checked = await send(ctx.backend, 'sales_invoice_validate', { invoice_id: id });
          const kind = sales.approvalKindFor(checked.errors);
          if (kind === 'MANY') {
            throw fieldFault(
              'approval_token',
              'More than one approval is needed for this invoice. Ask for each approval separately.',
            );
          }
          if (kind) approvals = sales.approvalTokenField(kind, req.approval_token);
        }
      }
      const res = await send(ctx.backend, 'sales_invoice_post', {
        client_request_id: req.client_request_id,
        invoice_id: id,
        acknowledged_warnings: req.acknowledged_warnings,
        tax_invoice: false,
        ...approvals,
      });
      return sales.invoiceFromBackend(res.invoice);
    }),
  ),
  sales_invoice_get: route('sales_invoice_get', async (ctx, req) => {
    if (req.id !== undefined) {
      return sales.invoiceFromBackend(await postedInvoice(ctx, req.id));
    }
    const number = req.number?.trim() ?? '';
    if (number === '') throw fieldFault('id', 'Give the invoice id or its number.');
    // The backend has no lookup by number: search by it and take the exact match.
    const found = await send(ctx.backend, 'sales_invoice_search', { number, limit: 50 });
    const hit = found.rows.find((r) => r.number === number);
    if (!hit) throw bridgeFault('NOT_FOUND', `No invoice is numbered ${number}.`);
    return sales.invoiceFromBackend(await postedInvoice(ctx, hit.id));
  }),
  sales_invoice_search: route('sales_invoice_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'sales_invoice_search', sales.invoiceSearchToBackend(req));
    // Each row is read in full (the screens show lines and totals); drafts are not invoices yet.
    const posted = res.rows.filter((r) => r.status !== 'DRAFT');
    return Promise.all(
      posted.map(async (r) => sales.invoiceFromBackend(await postedInvoice(ctx, r.id))),
    );
  }),
  sales_invoice_void: route('sales_invoice_void', async (ctx, req) =>
    // The backend void has no request id; a retry after a lost reply gets the refusal (already void).
    sales.invoiceFromBackend(
      await send(ctx.backend, 'sales_invoice_void', {
        invoice_id: req.invoice_id,
        reason: req.reason,
      }),
    ),
  ),
  sales_invoice_print: route('sales_invoice_print', async (ctx, req) => {
    const [doc, inv] = await Promise.all([
      send(ctx.backend, 'sales_invoice_print', { invoice_id: req.invoice_id }),
      send(ctx.backend, 'sales_invoice_get', { invoice_id: req.invoice_id }),
    ]);
    return sales.printPreviewFromText(
      doc,
      req.invoice_id,
      inv.number ?? '',
      req.kind ?? 'DOT_MATRIX',
    );
  }),

  // F07 — sales returns. A return from an invoice is a backend draft (`return_id`); the screen sends it
  // back as `draft.return_id`. Each line names its invoice line, so the backend takes item and price.
  sales_return_from_invoice: route('sales_return_from_invoice', async (ctx, req) => {
    const res = await ctx.ids.send('sales_return', req.invoice_id, (id) =>
      send(ctx.backend, 'sales_return_from_invoice', {
        client_request_id: id,
        invoice_id: req.invoice_id,
      }),
    );
    return sales.returnDraftFromBackend(
      res,
      await unitsFor(
        ctx,
        res.lines.map((l) => l.item_id),
      ),
    );
  }),
  sales_return_validate: route('sales_return_validate', async (ctx, req) => {
    const id = returnIdOf(req.draft);
    const saved = await send(
      ctx.backend,
      'sales_return_save_draft',
      sales.returnSaveRequest(req.draft, id),
    );
    const res = await send(ctx.backend, 'sales_return_validate', { return_id: id });
    return sales.returnValidateResult(
      saved,
      res,
      await unitsFor(
        ctx,
        saved.lines.map((l) => l.item_id),
      ),
    );
  }),
  sales_return_post: route('sales_return_post', async (ctx, req) => {
    const id = returnIdOf(req.draft);
    const current = await send(ctx.backend, 'sales_return_get', { return_id: id });
    if (current.status === 'DRAFT') {
      await send(ctx.backend, 'sales_return_save_draft', sales.returnSaveRequest(req.draft, id));
    }
    const res = await send(ctx.backend, 'sales_return_post', {
      return_id: id,
      client_request_id: req.client_request_id,
      acknowledged_warnings: req.acknowledged_warnings ?? [],
      ...(req.approval_token ? { approval_token: req.approval_token } : {}),
    });
    return sales.returnFromBackend(
      res.sales_return,
      await unitsFor(
        ctx,
        res.sales_return.lines.map((l) => l.item_id),
      ),
    );
  }),
  sales_return_list: route('sales_return_list', async (ctx, req) => {
    const res = await send(ctx.backend, 'sales_return_search', sales.returnSearchToBackend(req));
    // The list shows posted returns (a draft has no number yet); each is read in full.
    const details = await Promise.all(
      res.rows
        .filter((r) => r.status === 'POSTED')
        .map((r) => send(ctx.backend, 'sales_return_get', { return_id: r.id })),
    );
    const units = await unitsFor(
      ctx,
      details.flatMap((d) => d.lines.map((l) => l.item_id)),
    );
    return details.map((d) => sales.returnFromBackend(d, units));
  }),

  // F06 — day summary and cash-up (F06-FR-040, FR-041). The backend returns the screen's shapes, so
  // these pass straight through. The cash-up posts the count; a difference needs an approval token, and
  // the backend refuses it without one (APPROVAL_REQUIRED with the difference in its details).
  sales_day_summary: route('sales_day_summary', async (ctx, req) =>
    send(ctx.backend, 'sales_day_summary', req),
  ),
  cash_up_create: route('cash_up_create', async (ctx, req) =>
    send(ctx.backend, 'cash_up_create', req),
  ),
  cash_up_post: route('cash_up_post', async (ctx, req) => send(ctx.backend, 'cash_up_post', req)),

  // F20 — backups, restore, settings, integrity and maintenance (F20-FR-001…FR-009). Create-style
  // commands get a fresh client_request_id from the bridge (rule 9); the screen never sends one.
  backup_list: route('backup_list', async (ctx) => send(ctx.backend, 'backup_list', NONE)),
  backup_run: route('backup_run', async (ctx) =>
    send(ctx.backend, 'backup_run', { client_request_id: ctx.newId() }),
  ),
  backup_verify: route('backup_verify', async (ctx, req) =>
    send(ctx.backend, 'backup_verify', req),
  ),
  backup_manifest_get: route('backup_manifest_get', async (ctx, req) =>
    send(ctx.backend, 'backup_manifest_get', { id: req.id }),
  ),
  backup_test_restore: route('backup_test_restore', async (ctx, req) =>
    send(ctx.backend, 'backup_test_restore', { id: req.id }),
  ),
  backup_restore: route('backup_restore', async (ctx, req) =>
    send(ctx.backend, 'backup_restore', { id: req.id, client_request_id: ctx.newId() }),
  ),
  backup_settings_get: route('backup_settings_get', async (ctx) =>
    send(ctx.backend, 'backup_settings_get', NONE),
  ),
  backup_settings_update: route('backup_settings_update', async (ctx, req) =>
    send(ctx.backend, 'backup_settings_update', req),
  ),
  // F22 — master-data package import (owner only). A successful import clears the reference
  // cache, so item, customer, supplier and category pickers read the imported lists.
  masters_import_preview: route('masters_import_preview', async (ctx, req) =>
    send(ctx.backend, 'masters_import_preview', req),
  ),
  masters_import_apply: route('masters_import_apply', async (ctx, req) => {
    const res = await send(ctx.backend, 'masters_import_apply', req);
    ctx.refs.clear();
    return res;
  }),
  integrity_check_run: route('integrity_check_run', async (ctx) =>
    send(ctx.backend, 'integrity_check_run', NONE),
  ),
  maintenance_run: route('maintenance_run', async (ctx) =>
    send(ctx.backend, 'maintenance_run', { client_request_id: ctx.newId() }),
  ),

  // F10 — receipts. A receipt is auto-allocated to the oldest open items; the screen has no
  // allocation step yet. Warnings come back refused (with their keys) until the screen acknowledges.
  receipt_validate: route('receipt_validate', async (ctx, req) => {
    const [customer, openItems, res] = await Promise.all([
      send(ctx.backend, 'customers_get', { id: req.customer_id }),
      send(ctx.backend, 'ar_open_items', { customer_id: req.customer_id }),
      send(
        ctx.backend,
        'receipt_validate',
        recv.receiptRequestToBackend({
          customerId: req.customer_id,
          tenders: [{ kind: 'CASH', amount: req.amount }],
          clientRequestId: ctx.newId(),
          acknowledged: [],
        }),
      ),
    ]);
    return recv.receiptValidateFromBackend({
      customerId: req.customer_id,
      customerName: customer.name,
      openTotal: openItems.balance,
      res,
    });
  }),
  receipt_post: route('receipt_post', async (ctx, req) => {
    const tenders = await receiptTenders(ctx, req.tenders);
    const res = await send(
      ctx.backend,
      'receipt_post',
      recv.receiptRequestToBackend({
        customerId: req.customer_id,
        ...(req.business_date !== undefined ? { businessDate: req.business_date } : {}),
        tenders,
        ...(req.note !== undefined ? { note: req.note } : {}),
        clientRequestId: req.client_request_id,
        acknowledged: req.acknowledged_warnings ?? [],
      }),
    );
    const customer = await send(ctx.backend, 'customers_get', { id: req.customer_id });
    return {
      receipt: recv.receiptFromBackend(res.receipt),
      customer: master.customerFromBackend(customer),
    };
  }),

  // F10 — receivables. Open items and the ledger are read by customer; ageing is as at a date.
  ar_open_items: route('ar_open_items', async (ctx, req) => {
    const res = await send(ctx.backend, 'ar_open_items', { customer_id: req.customer_id });
    return res.items
      .filter((i) => req.include_settled === true || i.status !== 'SETTLED')
      .map((i) => recv.openItemFromBackend(i, req.customer_id));
  }),
  ar_ledger: route('ar_ledger', async (ctx, req) => {
    const res = await send(ctx.backend, 'ar_ledger', {
      customer_id: req.customer_id,
      ...(req.from !== undefined ? { from: req.from } : {}),
      ...(req.to !== undefined ? { to: req.to } : {}),
    });
    return recv.ledgerFromBackend(req.customer_id, res.opening_balance, res.lines);
  }),
  ar_ageing: route('ar_ageing', async (ctx, req) =>
    recv.ageingFromBackend(
      await send(ctx.backend, 'ar_ageing', req.as_of !== undefined ? { as_of: req.as_of } : {}),
    ),
  ),

  // F11 — cheques. The register lists by the backend filters; the due filter is applied on the rows.
  // Only clearing is an action the screen has a backend command for; deposit and return are refused.
  cheques_search: route('cheques_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'cheques_search', recv.chequesSearchToBackend(req));
    const due = req.due ?? 'ALL';
    return res.cheques.filter((c) => recv.dueMatches(due, c)).map(recv.chequeFromBackend);
  }),
  cheque_action: route('cheque_action', async (ctx, req) => {
    switch (req.action) {
      case 'CLEAR':
        return recv.chequeFromDetail(
          await send(ctx.backend, 'cheque_clear', { cheque_id: req.cheque_id }),
        );
      case 'DEPOSIT':
        return depositCheques(ctx, req);
      case 'RETURN': {
        if (req.return_reason === undefined) {
          throw fieldFault('return_reason', 'Choose why the cheque was returned.');
        }
        const res = await send(
          ctx.backend,
          'cheque_return',
          recv.returnToBackend({
            chequeId: req.cheque_id,
            reason: req.return_reason,
            charges: req.charges ?? 0,
            recover: req.recover ?? false,
            ...(req.business_date !== undefined ? { businessDate: req.business_date } : {}),
            ...(req.reason !== undefined ? { note: req.reason } : {}),
          }),
        );
        return recv.chequeFromDetail(res.cheque);
      }
      case 'REDEPOSIT': {
        if (req.bank_account_id === undefined) {
          throw fieldFault('bank_account_id', 'Choose the bank account to deposit to.');
        }
        const bankAccountId = req.bank_account_id;
        const res = await ctx.ids.send('redeposit', req, (id) =>
          send(
            ctx.backend,
            'cheque_redeposit',
            recv.redepositToBackend({
              clientRequestId: id,
              chequeId: req.cheque_id,
              bankAccountId,
              ...(req.business_date !== undefined ? { businessDate: req.business_date } : {}),
            }),
          ),
        );
        return recv.chequeFromDetail(res.cheque);
      }
      case 'CLOSE':
      case 'ISSUED_CANCEL': {
        const reason = req.reason?.trim() ?? '';
        if (reason === '') throw fieldFault('reason', 'Enter the reason.');
        const command = req.action === 'CLOSE' ? 'cheque_close' : 'cheque_issued_cancel';
        return recv.chequeFromDetail(
          await send(ctx.backend, command, { cheque_id: req.cheque_id, reason }),
        );
      }
    }
  }),
  gl_voucher_print: route('gl_voucher_print', async (ctx, req) =>
    printing.glTextPreview(
      await send(ctx.backend, 'gl_voucher_print', { voucher_id: req.voucher_id }),
      {
        docType: 'GL_VOUCHER',
        docId: req.voucher_id,
        docNo: `#${req.voucher_id}`,
        kind: 'DOT_MATRIX',
      },
    ),
  ),
  gl_journal_print: route('gl_journal_print', async (ctx, req) =>
    printing.glTextPreview(
      await send(ctx.backend, 'gl_journal_print', { entry_id: req.entry_id }),
      { docType: 'GL_JOURNAL', docId: req.entry_id, docNo: `#${req.entry_id}`, kind: 'DOT_MATRIX' },
    ),
  ),
  gl_accounts_list: route('gl_accounts_list', (ctx, req) =>
    send(ctx.backend, 'gl_accounts_list', req),
  ),
  bank_accounts_list: route('bank_accounts_list', async (ctx, req) => {
    const res = await send(
      ctx.backend,
      'bank_accounts_list',
      req.include_inactive !== undefined ? { include_inactive: req.include_inactive } : {},
    );
    return res.bank_accounts.map(recv.bankAccountFromBackend);
  }),
  bank_refs_list: route('bank_refs_list', async (ctx) => {
    const res = await send(ctx.backend, 'refdata_list', { kind: 'BANK' });
    return res.entries.flatMap((e) =>
      e.is_active && e.id !== null ? [{ id: e.id, name: e.name }] : [],
    );
  }),
  bank_accounts_create: route('bank_accounts_create', async (ctx, req) =>
    recv.bankAccountFromBackend(await send(ctx.backend, 'bank_accounts_create', req)),
  ),
  bank_accounts_update: route('bank_accounts_update', async (ctx, req) =>
    recv.bankAccountFromBackend(await send(ctx.backend, 'bank_accounts_update', req)),
  ),

  // F16 — bank and cash accounts (F16-FR-003), the cash and bank books (F16-FR-030) and the bank
  // reconciliation (F16-FR-032). The backend answers the screens' shapes; the list is unwrapped.
  cash_accounts_list: route('cash_accounts_list', async (ctx, req) => {
    const res = await send(ctx.backend, 'cash_accounts_list', req);
    return res.cash_accounts;
  }),
  cash_accounts_create: route('cash_accounts_create', (ctx, req) =>
    send(ctx.backend, 'cash_accounts_create', req),
  ),
  cash_accounts_update: route('cash_accounts_update', (ctx, req) =>
    send(ctx.backend, 'cash_accounts_update', req),
  ),
  cash_book: route('cash_book', (ctx, req) => send(ctx.backend, 'cash_book', req)),
  bank_book: route('bank_book', (ctx, req) => send(ctx.backend, 'bank_book', req)),
  bank_rec_list: route('bank_rec_list', (ctx, req) => send(ctx.backend, 'bank_rec_list', req)),
  bank_rec_start: route('bank_rec_start', (ctx, req) => send(ctx.backend, 'bank_rec_start', req)),
  bank_rec_get: route('bank_rec_get', (ctx, req) => send(ctx.backend, 'bank_rec_get', req)),
  bank_rec_toggle: route('bank_rec_toggle', (ctx, req) =>
    send(ctx.backend, 'bank_rec_toggle', req),
  ),
  bank_rec_add_adjustment: route('bank_rec_add_adjustment', (ctx, req) =>
    send(ctx.backend, 'bank_rec_add_adjustment', req),
  ),
  bank_rec_finish: route('bank_rec_finish', (ctx, req) =>
    send(ctx.backend, 'bank_rec_finish', req),
  ),
  bank_rec_cancel: route('bank_rec_cancel', (ctx, req) =>
    send(ctx.backend, 'bank_rec_cancel', req),
  ),
  bank_rec_report: route('bank_rec_report', (ctx, req) =>
    send(ctx.backend, 'bank_rec_report', req),
  ),
  recurring_templates_list: route('recurring_templates_list', (ctx) =>
    send(ctx.backend, 'recurring_templates_list', NONE),
  ),
  recurring_template_create: route('recurring_template_create', (ctx, req) =>
    send(ctx.backend, 'recurring_template_create', req),
  ),
  recurring_template_update: route('recurring_template_update', (ctx, req) =>
    send(ctx.backend, 'recurring_template_update', req),
  ),
  recurring_generate: route('recurring_generate', (ctx, req) =>
    send(ctx.backend, 'recurring_generate', req),
  ),
  recurring_instances_list: route('recurring_instances_list', (ctx, req) =>
    send(ctx.backend, 'recurring_instances_list', req),
  ),
  recurring_instance_post: route('recurring_instance_post', (ctx, req) =>
    send(ctx.backend, 'recurring_instance_post', req),
  ),
  recurring_instance_skip: route('recurring_instance_skip', (ctx, req) =>
    send(ctx.backend, 'recurring_instance_skip', req),
  ),
  gl_voucher_post: route('gl_voucher_post', (ctx, req) =>
    send(ctx.backend, 'gl_voucher_post', req),
  ),
  gl_voucher_reverse: route('gl_voucher_reverse', (ctx, req) =>
    send(ctx.backend, 'gl_voucher_reverse', req),
  ),
  gl_voucher_get: route('gl_voucher_get', (ctx, req) => send(ctx.backend, 'gl_voucher_get', req)),
  gl_vouchers_list: route('gl_vouchers_list', (ctx, req) =>
    send(ctx.backend, 'gl_vouchers_list', req),
  ),
  gl_journal_post: route('gl_journal_post', (ctx, req) =>
    send(ctx.backend, 'gl_journal_post', req),
  ),
  gl_journal_reversals_run: route('gl_journal_reversals_run', (ctx, req) =>
    send(ctx.backend, 'gl_journal_reversals_run', req),
  ),
  gl_journal_reverse: route('gl_journal_reverse', (ctx, req) =>
    send(ctx.backend, 'gl_journal_reverse', req),
  ),
  day_book: route('day_book', (ctx, req) => send(ctx.backend, 'day_book', req)),
  tax_settings_update: route('tax_settings_update', (ctx, req) =>
    send(ctx.backend, 'tax_settings_update', req),
  ),
  tax_codes_list: route('tax_codes_list', (ctx, req) => send(ctx.backend, 'tax_codes_list', req)),
  tax_codes_create: route('tax_codes_create', (ctx, req) =>
    send(ctx.backend, 'tax_codes_create', req),
  ),
  tax_codes_update: route('tax_codes_update', (ctx, req) =>
    send(ctx.backend, 'tax_codes_update', req),
  ),
  tax_codes_deactivate: route('tax_codes_deactivate', (ctx, req) =>
    send(ctx.backend, 'tax_codes_deactivate', req),
  ),
  tax_rates_add: route('tax_rates_add', (ctx, req) => send(ctx.backend, 'tax_rates_add', req)),
  tax_report_output: route('tax_report_output', (ctx, req) =>
    send(ctx.backend, 'tax_report_output', req),
  ),
  tax_report_input: route('tax_report_input', (ctx, req) =>
    send(ctx.backend, 'tax_report_input', req),
  ),
  tax_report_summary: route('tax_report_summary', (ctx, req) =>
    send(ctx.backend, 'tax_report_summary', req),
  ),
  tax_settlement_preview: route('tax_settlement_preview', (ctx, req) =>
    send(ctx.backend, 'tax_settlement_preview', req),
  ),
  tax_settle: route('tax_settle', (ctx, req) => send(ctx.backend, 'tax_settle', req)),
  tax_enable: route('tax_enable', (ctx, req) => send(ctx.backend, 'tax_enable', req)),
  tax_settings_get: route('tax_settings_get', (ctx) => send(ctx.backend, 'tax_settings_get', NONE)),
  tax_disable: route('tax_disable', (ctx) => send(ctx.backend, 'tax_disable', NONE)),
  // F16 fiscal periods and year-end close (F16-FR-040..042)
  periods_list: route('periods_list', (ctx, req) => send(ctx.backend, 'periods_list', req)),
  periods_setup: route('periods_setup', (ctx, req) => send(ctx.backend, 'periods_setup', req)),
  periods_close: route('periods_close', (ctx, req) => send(ctx.backend, 'periods_close', req)),
  periods_reopen: route('periods_reopen', (ctx, req) => send(ctx.backend, 'periods_reopen', req)),
  year_close_preview: route('year_close_preview', (ctx, req) =>
    send(ctx.backend, 'year_close_preview', req),
  ),
  year_close: route('year_close', (ctx, req) => send(ctx.backend, 'year_close', req)),

  // F05 — stock counts, normal and opening (F05-FR-020..026). The count is one whole document: its
  // lines come with every read. Posting reads the count again so the screen has its lines.
  stock_count_create: route('stock_count_create', async (ctx, req) => {
    const scope = await countScopeToBackend(ctx, req.scope);
    const res = await send(
      ctx.backend,
      'stock_count_create',
      stockCounts.createRequestToBackend(req, scope),
    );
    return stockCounts.countFromDetail(res);
  }),
  stock_count_add_lines: route('stock_count_add_lines', async (ctx, req) =>
    stockCounts.countFromDetail(
      await send(ctx.backend, 'stock_count_add_lines', stockCounts.addLinesToBackend(req)),
    ),
  ),
  stock_count_scan: route('stock_count_scan', async (ctx, req) =>
    stockCounts.countFromDetail(
      await send(ctx.backend, 'stock_count_scan', {
        count_id: req.count_id,
        barcode: req.barcode.trim(),
        ...(req.qty !== undefined ? { qty: req.qty } : {}),
        ...(req.approval_token ? { approval_token: req.approval_token } : {}),
      }),
    ),
  ),
  stock_count_get: route('stock_count_get', async (ctx, req) =>
    stockCounts.countFromDetail(
      await send(ctx.backend, 'stock_count_get', { count_id: req.count_id }),
    ),
  ),
  stock_count_variance: route('stock_count_variance', async (ctx, req) =>
    stockCounts.varianceFromBackend(
      await send(ctx.backend, 'stock_count_variance', { count_id: req.count_id }),
    ),
  ),
  stock_count_post: route('stock_count_post', async (ctx, req) => {
    const posted = await send(
      ctx.backend,
      'stock_count_post',
      stockCounts.postRequestToBackend(req),
    );
    const whole = await send(ctx.backend, 'stock_count_get', { count_id: req.count_id });
    return {
      ...stockCounts.postResultFromBackend(posted),
      count: stockCounts.countFromDetail(whole),
    };
  }),
  stock_count_cancel: route('stock_count_cancel', async (ctx, req) =>
    stockCounts.countFromDetail(
      await send(ctx.backend, 'stock_count_cancel', { count_id: req.count_id }),
    ),
  ),

  // F05 — stock adjustments (F05-FR-030/031). A draft holds the lines; the post moves stock. Negative
  // stock is a warning under the warn policy: the screen acknowledges it, the backend refuses without it.
  stock_adjustment_create: route('stock_adjustment_create', async (ctx, req) =>
    stockCounts.adjustmentFromBackend(
      await send(
        ctx.backend,
        'stock_adjustment_create',
        stockCounts.adjustmentCreateToBackend(req),
      ),
    ),
  ),
  stock_adjustment_update: route('stock_adjustment_update', async (ctx, req) =>
    stockCounts.adjustmentFromBackend(
      await send(
        ctx.backend,
        'stock_adjustment_update',
        stockCounts.adjustmentUpdateToBackend(req),
      ),
    ),
  ),
  stock_adjustment_get: route('stock_adjustment_get', async (ctx, req) =>
    stockCounts.adjustmentFromBackend(
      await send(ctx.backend, 'stock_adjustment_get', { adjustment_id: req.adjustment_id }),
    ),
  ),
  stock_adjustment_post: route('stock_adjustment_post', async (ctx, req) =>
    stockCounts.adjustmentPostFromBackend(
      await send(ctx.backend, 'stock_adjustment_post', stockCounts.adjustmentPostToBackend(req)),
    ),
  ),

  // F09 — insurance claim bills (F09 §5). A bill is a claim document: no stock, receivable, ledger or
  // commission effect. The backend numbers it on issue; a revision is a new draft of an issued bill.
  insurance_bill_create: route('insurance_bill_create', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_create', insurance.createToBackend(req)),
    ),
  ),
  insurance_bill_update: route('insurance_bill_update', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_update', insurance.updateToBackend(req)),
    ),
  ),
  insurance_bill_issue: route('insurance_bill_issue', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_issue', { bill_id: req.bill_id }),
    ),
  ),
  insurance_bill_revise: route('insurance_bill_revise', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_revise', { bill_id: req.bill_id }),
    ),
  ),
  insurance_bill_cancel: route('insurance_bill_cancel', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_cancel', {
        bill_id: req.bill_id,
        reason: req.reason,
      }),
    ),
  ),
  insurance_bill_get: route('insurance_bill_get', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_get', { bill_id: req.bill_id }),
    ),
  ),
  insurance_bill_search: route('insurance_bill_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'insurance_bill_search', insurance.searchToBackend(req));
    return res.rows.map(insurance.summaryFromBackend);
  }),
  insurance_bill_print: route('insurance_bill_print', async (ctx, req) =>
    insurance.printFromBackend(
      await send(ctx.backend, 'insurance_bill_print', { bill_id: req.bill_id }),
    ),
  ),
  insurance_bill_from_invoice: route('insurance_bill_from_invoice', async (ctx, req) =>
    insurance.billFromBackend(
      await send(ctx.backend, 'insurance_bill_from_invoice', {
        client_request_id: req.client_request_id,
        invoice_id: req.invoice_id,
      }),
    ),
  ),

  // F14 — labels. The backend makes a label job per GRN first; a preview reads a job kept per user,
  // GRN and template (the request id replays it), and a print makes a job of its own.
  label_templates_list: route('label_templates_list', async (ctx) => {
    const res = await send(ctx.backend, 'label_templates_list', NONE);
    return res.templates.map(labels.labelTemplateFromBackend);
  }),
  label_template_save: route('label_template_save', async (ctx, req) => {
    // A template with an id is changed in place (versioned by the backend); without one it is new.
    const res =
      req.id === null
        ? await ctx.ids.send('label_template', req, (id) =>
            send(ctx.backend, 'label_templates_create', {
              client_request_id: id,
              name: req.name,
              kind: req.kind,
              layout: req.layout,
              is_default: req.is_default,
            }),
          )
        : await send(ctx.backend, 'label_templates_update', {
            id: req.id,
            name: req.name,
            layout: req.layout,
            is_default: req.is_default,
          });
    return labels.labelTemplateFromBackend(res);
  }),
  labels_sheet_preview: route('labels_sheet_preview', async (ctx, req) => {
    const [me, list] = await Promise.all([
      session(ctx),
      send(ctx.backend, 'label_templates_list', NONE),
    ]);
    const template = labels.pickTemplate(list.templates, req.template_id);
    if (!template) throw bridgeFault('NOT_FOUND', 'No label template is set up.');
    const job = await labelJobFor(
      ctx,
      req.source,
      template.id,
      labels.previewRequestId(me.user.id, req.source, template.id),
    );
    return labelSheet(ctx, req.source, job, template, req.start_position ?? 0);
  }),
  labels_sheet_print: route('labels_sheet_print', async (ctx, req) => {
    // Each print is a new job (its own request id), so a reprint is a new record, not a replay. Only a
    // retry of a print that got no answer keeps its ids: the job's stays open until the print worked.
    const job = await labelJobFor(
      ctx,
      req.source,
      req.template_id,
      ctx.ids.idFor('labels_job', req),
    );
    const res = await ctx.ids.send('labels_print', req, (id) =>
      send(ctx.backend, 'labels_print', {
        client_request_id: id,
        job_id: job.id,
        ...(req.start_position > 0 ? { start_position: req.start_position } : {}),
      }),
    );
    ctx.ids.done('labels_job');
    return labels.labelsPrintFromBackend(res, new Date().toISOString());
  }),
  labels_decode: route('labels_decode', async (ctx, req) => {
    const res = await send(ctx.backend, 'labels_decode', { code: req.code });
    return labels.decodeFromBackend(res);
  }),
  label_counts_posted: route('label_counts_posted', async (ctx) => {
    const res = await send(ctx.backend, 'stock_count_list', { status: 'POSTED', limit: 100 });
    return res.counts.map(labels.countOptionFromBackend);
  }),

  // F19 — printers and templates. The set-up is read from the backend's profiles, the document map,
  // the templates, and the newest posted invoice and GRN (the samples the screen previews).
  printers_setup: route('printers_setup', async (ctx) => {
    const [profiles, mappings, templates, invoices, grns] = await Promise.all([
      send(ctx.backend, 'printer_profiles_list', NONE),
      send(ctx.backend, 'document_printer_map_get', NONE),
      send(ctx.backend, 'document_templates_list', NONE),
      send(ctx.backend, 'sales_invoice_search', { status: 'POSTED', limit: 1 }),
      send(ctx.backend, 'grn_search', { status: 'POSTED', limit: 1 }),
    ]);
    return printing.printerSetupFromBackend({
      profiles: profiles.profiles,
      mappings: mappings.entries,
      templates: templates.templates,
      sampleInvoiceId: invoices.rows[0]?.id ?? null,
      sampleGrnId: grns.rows[0]?.id ?? null,
    });
  }),
  templates_list: route('templates_list', async (ctx) => {
    const res = await send(ctx.backend, 'document_templates_list', NONE);
    return res.templates.map(printing.templateFromBackend);
  }),
  // F19-FR-007: a template family is created once; every later save is a new version. A new template
  // that is to be the default is set so by a second call, since create takes no default flag.
  template_save: route('template_save', async (ctx, req) => {
    if (req.id === null) {
      const created = await ctx.ids.send('template', req, (id) =>
        send(ctx.backend, 'document_templates_create', printing.templateCreateToBackend(req, id)),
      );
      if (!req.is_default) return printing.templateFromBackend(created);
      const made = await send(
        ctx.backend,
        'document_templates_update',
        printing.templateUpdateToBackend({ ...req, id: created.id }),
      );
      return printing.templateFromBackend(made);
    }
    const updated = await send(
      ctx.backend,
      'document_templates_update',
      printing.templateUpdateToBackend({ ...req, id: req.id }),
    );
    return printing.templateFromBackend(updated);
  }),
  print_log_list: route('print_log_list', async (ctx, req) => {
    const res = await send(ctx.backend, 'print_log_list', {
      ...(req.doc_type ? { doc_type: printing.docTypeToBackendName(req.doc_type) as DocType } : {}),
      ...(req.doc_id !== undefined ? { doc_id: req.doc_id } : {}),
      limit: req.limit ?? 50,
    });
    return printing.printLogFromBackend(res.entries);
  }),
  print_preview: route('print_preview', async (ctx, req) => {
    const doc = printing.docTypeToBackend(req.doc_type);
    if (doc === null) {
      throw notImplemented(
        'print_preview',
        'F18 report print preview: no backend report command in this build.',
      );
    }
    // A named template decides the printer kind (the backend refuses a template on another kind).
    let kind = printing.printerKindFor(req.kind);
    if (req.template_id !== undefined) {
      const list = await send(ctx.backend, 'document_templates_list', NONE);
      const tpl = list.templates.find((t) => t.id === req.template_id);
      if (!tpl) throw bridgeFault('NOT_FOUND', `Template ${req.template_id} is not set up.`);
      kind = tpl.printer_kind;
    }
    const [res, docNo] = await Promise.all([
      send(
        ctx.backend,
        'print_preview',
        printing.printPreviewToBackend(doc, req.doc_id, kind, req.template_id),
      ),
      documentNumber(ctx, req.doc_type, req.doc_id),
    ]);
    return printing.printPreviewFromBackend(res, {
      docType: req.doc_type,
      docId: req.doc_id,
      docNo,
      kind,
    });
  }),

  // F18 — reports and the dashboard. A run, an export and a print each read the same report, so the
  // figures on screen, in the file and on the printout are the same (F18-AC-003). Presets are per user.
  report_run: route('report_run', async (ctx, req) =>
    reports.reportResultFromBackend(
      await send(ctx.backend, 'report_run', {
        report_id: reports.reportIdToBackend(req.report_id),
        filters: reports.filtersToBackend(req.filters),
        page: req.page,
        page_size: req.page_size,
      }),
    ),
  ),
  report_export: route('report_export', async (ctx, req) =>
    reports.exportFromBackend(
      await send(ctx.backend, 'report_export', {
        report_id: reports.reportIdToBackend(req.report_id),
        filters: reports.filtersToBackend(req.filters),
        format: req.format,
      }),
    ),
  ),
  report_print: route('report_print', async (ctx, req) => {
    const kind = reports.printKindToBackend(req.kind);
    const res = await send(ctx.backend, 'report_print', {
      report_id: reports.reportIdToBackend(req.report_id),
      filters: reports.filtersToBackend(req.filters),
      kind,
    });
    return reports.printPreviewFromBackend(res, { reportId: req.report_id, kind });
  }),
  report_presets_list: route('report_presets_list', async (ctx) =>
    reports.presetsFromBackend(await send(ctx.backend, 'report_presets_list', NONE)),
  ),
  report_presets_save: route('report_presets_save', async (ctx, req) =>
    reports.presetFromBackend(
      await ctx.ids.send('report_preset', req, (id) =>
        send(ctx.backend, 'report_presets_save', {
          client_request_id: id,
          report_id: reports.reportIdToBackend(req.report_id),
          name: req.name,
          filters: reports.filtersToBackend(req.filters),
        }),
      ),
    ),
  ),
  // F08 — quotations and proforma invoices. The screen keeps the whole draft; the draft carries the
  // backend quotation id once quotation_new_draft has created it, so a save updates that quotation.
  // A save with no id and no draft id creates the quotation first. Nothing here moves stock or money.
  quotation_new_draft: route('quotation_new_draft', async (ctx) => {
    const res = await send(ctx.backend, 'quotation_new_draft', { client_request_id: ctx.newId() });
    return quotations.newDraftFromBackend(res);
  }),
  quotation_validate: route('quotation_validate', async (ctx, req) => {
    const res = await send(
      ctx.backend,
      'quotation_validate',
      quotations.validateRequest(req.draft),
    );
    return quotations.validateResult(res);
  }),
  quotation_save: route('quotation_save', async (ctx, req) => {
    let id = quotations.quotationIdOf(req.draft, req.quotation_id);
    if (id === undefined) {
      // Open until the save worked: a retry fills the same draft, not a second one.
      const created = await send(ctx.backend, 'quotation_new_draft', {
        client_request_id: ctx.ids.idFor('quotation_draft', req.draft),
      });
      id = created.id;
    }
    const saved = await send(ctx.backend, 'quotation_save', quotations.saveRequest(id, req.draft));
    ctx.ids.done('quotation_draft');
    return quotations.quotationFromBackend(saved);
  }),
  quotation_list: route('quotation_list', async (ctx, req) => {
    const { rows } = await send(ctx.backend, 'quotation_list', quotations.listToBackend(req));
    return rows.map(quotations.summaryFromBackend);
  }),
  quotation_get: route('quotation_get', async (ctx, req) => {
    const res = await send(
      ctx.backend,
      'quotation_get',
      req.number !== undefined ? { number: req.number } : { quotation_id: req.id ?? 0 },
    );
    return quotations.quotationFromBackend(res);
  }),
  // A saved quotation may still be a DRAFT here (Issue is a separate action). The backend converts only
  // an ISSUED quotation, so a DRAFT is issued first (quotation_issue, which validates it and numbers
  // it). Issue errors and convert errors come back unchanged. Expired quotations are not re-priced
  // here: `reprice` is passed through as the caller set it, and the backend refuses an expired one
  // without it.
  quotation_convert_to_invoice: route('quotation_convert_to_invoice', async (ctx, req) => {
    const current = await send(ctx.backend, 'quotation_get', { quotation_id: req.id });
    if (current.status === 'DRAFT') {
      await send(ctx.backend, 'quotation_issue', { quotation_id: req.id });
    }
    const res = await ctx.ids.send('quotation_convert', req, (id) =>
      send(ctx.backend, 'quotation_convert_to_invoice', {
        client_request_id: id,
        ...quotations.convertRequest(req),
      }),
    );
    return quotations.convertResult(res);
  }),
  dashboard_get: route('dashboard_get', async (ctx) => {
    const me = await session(ctx);
    const perms = me.permissions;
    // The recent list reads invoices through the invoice search, which needs one of these two.
    const canSearch = perms.includes('sales.invoice.create') || perms.includes('sales.reprint');
    const [dash, search] = await Promise.all([
      send(ctx.backend, 'dashboard_get', NONE),
      canSearch
        ? send(ctx.backend, 'sales_invoice_search', { status: 'POSTED', limit: 5 })
        : Promise.resolve({ rows: [] }),
    ]);
    const recent = await Promise.all(
      search.rows.map(async (r) => sales.invoiceFromBackend(await postedInvoice(ctx, r.id))),
    );
    return reports.dashboardFromBackend(dash, recent, me.user.id, perms);
  }),
} satisfies Partial<RouteTable>;

type RouteTable = { [C in ImplementedCommand]: Route<C> };

/**
 * UI commands with no translation yet, and why. The backend command that would serve them is
 * named where one exists; the UI payload for it is not translated in this slice.
 */
export const UNMAPPED = {
  // F18 reports
  // Backend commands with no screen call yet (listed so every contract name is classified)
  users_get: 'F01 users: no screen reads one user yet (the users list covers it).',
  roles_get: 'F01 roles: no screen reads one role yet (the roles list covers it).',
  // Prototype only: the backend never has these
  proto_demo_users: 'Prototype only: not available in the real backend.',
  proto_session_get: 'Prototype only: not available in the real backend.',
} satisfies Record<string, string>;

/** Every command the bridge knows. A UI command missing from both lists is a compile error. */
type Covered = keyof typeof MAPPED | keyof typeof UNMAPPED;
type Missing = Exclude<ImplementedCommand, Covered>;
export const ROUTE_COVERAGE: [Missing] extends [never] ? true : Missing = true;

export function unmappedReason(cmd: string): string | undefined {
  return Object.hasOwn(UNMAPPED, cmd) ? UNMAPPED[cmd as keyof typeof UNMAPPED] : undefined;
}

export function isMapped(cmd: string): boolean {
  return Object.hasOwn(MAPPED, cmd);
}
