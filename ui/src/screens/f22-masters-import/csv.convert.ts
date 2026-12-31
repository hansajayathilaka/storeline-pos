// Turns items, customers and suppliers spreadsheets into one `storeline-seed` v1 package, the same
// package the JSON import sends (schema and rules: crates/sl-app/src/seed.rs, which checks it again).
// Pure and linear in the rows. Nothing is guessed, cut or dropped: every value that cannot be read is
// an error with its row, column and reason, and a package is built only when there are none.
//
// The import overwrites the company name, category and unit rows it is given, so the shop's own
// values are passed in and sent back unchanged.
import type { CompanyProfile, RefListEntry } from '../../lib/api/types';
import { parseMoney, parsePct, parseQty, type ParseResult } from '../../lib/format';
import type { CsvTable } from './csv';
import { CSV_COLUMNS, fieldOf, type CsvKind } from './csv.columns';

export const SEED_FORMAT = 'storeline-seed';
export const SEED_VERSION = 1;
/** The largest package the backend accepts (sl-contract `MAX_PACKAGE_BYTES`). */
const MAX_CONTENT_BYTES = 16 * 1024 * 1024;
/** The package inside its JSON request: the HTTP adapter allows 1 MiB more; 4 KiB is kept for the rest. */
const MAX_BODY_BYTES = MAX_CONTENT_BYTES + 1024 * 1024 - 4096;

const MAX_DESCRIPTION = 80;
const MAX_REF_NAME = 60;
const MAX_REF_CODE = 10;
/** The app's default for a new supplier (F12), used for a blank cell. */
const DEFAULT_TERMS_DAYS = 30;

export interface CsvSource {
  name: string;
  kind: CsvKind;
  table: CsvTable;
}

/** What the shop already holds. Lists include inactive entries. */
export interface ShopData {
  company: CompanyProfile;
  units: readonly RefListEntry[];
  categories: readonly RefListEntry[];
  makes: readonly RefListEntry[];
}

export type CsvErrorCode =
  // The shop, a file or a heading.
  | 'COMPANY_NAME'
  | 'NO_ROWS'
  | 'PACKAGE_TOO_LARGE'
  | 'STOCK_COLUMN'
  | 'BALANCE_COLUMN'
  | 'UNKNOWN_COLUMN'
  | 'NO_HEADING'
  | 'REPEATED_COLUMN'
  | 'MISSING_COLUMN'
  | 'CELL_COUNT'
  // One cell.
  | 'REQUIRED'
  | 'SPREADSHEET_ERROR'
  | 'SCIENTIFIC'
  | 'LINE_BREAK'
  | 'TOO_LONG'
  | 'INVALID_ITEM_CODE'
  | 'INVALID_PARTY_CODE'
  | 'INVALID_CATEGORY_CODE'
  | 'INVALID_UNIT_CODE'
  | 'INVALID_NAME'
  | 'INVALID_NUMBER'
  | 'AMBIGUOUS_NUMBER'
  | 'NEGATIVE'
  | 'TOO_MANY_DECIMALS'
  | 'WHOLE_UNIT'
  | 'INVALID_DAYS'
  | 'INVALID_YES_NO'
  | 'INVALID_GROUP'
  | 'INVALID_BARCODE'
  | 'EAN13_CHECK'
  | 'MIN_ABOVE_PRICE'
  // Against other rows, files or the shop.
  | 'DUPLICATE_CODE'
  | 'DUPLICATE_BARCODE'
  | 'CATEGORY_CODE_CONFLICT'
  | 'CATEGORY_CODE_USED'
  | 'UNKNOWN_UNIT'
  | 'UNIT_DECIMALS_CONFLICT'
  | 'INACTIVE'
  | 'UNKNOWN_SUPPLIER';

export interface CsvError {
  file: string;
  /** The spreadsheet row (headings are row 1); null for the whole file. */
  row: number | null;
  /** The heading as the file has it. */
  column: string | null;
  code: CsvErrorCode;
  params: Record<string, string | number>;
}

interface SeedCategory {
  short_code: string;
  name: string;
  default_margin_bp: number;
}

interface SeedUnit {
  code: string;
  name: string;
  allows_decimal: boolean;
}

interface SeedSupplier {
  code: string;
  name: string;
  short_name: string;
  city: string;
  mobile: string;
  terms_days: number;
  is_active: boolean;
  address1: string;
  address2: string;
  address3: string;
  phone: string;
}

interface SeedCustomer {
  code: string;
  name: string;
  address1: string;
  address2: string;
  address3: string;
  city: string;
  mobile: string;
  phone: string;
  group: CustomerGroup;
  credit_limit: number;
  credit_days: number;
  on_hold: boolean;
  is_active: boolean;
  contact_person: string;
  email: string;
}

interface SeedItem {
  code: string;
  part_no: string;
  description: string;
  category: string;
  make: string | null;
  unit: string;
  is_stock: boolean;
  bin_location: string;
  selling_price: number;
  min_price: number | null;
  last_cost: number;
  margin_bp: number;
  last_supplier_discount_bp: number;
  reorder_level: number;
  reorder_qty: number;
  preferred_supplier: string | null;
  barcodes: string[];
  fitments: never[];
  equivalents: never[];
  is_active: boolean;
}

/** `SeedFile` of crates/sl-app/src/seed.rs. Unknown fields are refused there. */
export interface SeedPackage {
  format: typeof SEED_FORMAT;
  version: typeof SEED_VERSION;
  generated_from: string;
  company: {
    name: string;
    proprietor: string;
    address1: string;
    address2: string;
    address3: string;
    phone1: string;
    phone2: string;
    email: string;
    br_no: string;
    tax_reg_no: string;
    tagline: string;
    footer: string;
  };
  categories: SeedCategory[];
  makes: string[];
  vehicle_brands: never[];
  vehicle_models: never[];
  countries: never[];
  units: SeedUnit[];
  banks: never[];
  suppliers: SeedSupplier[];
  customers: SeedCustomer[];
  mechanics: never[];
  items: SeedItem[];
  demo_users: never[];
}

type CustomerGroup = 'RETAIL' | 'MECHANIC' | 'TRADE' | 'OTHER';
const GROUPS: Readonly<Record<string, CustomerGroup>> = {
  retail: 'RETAIL',
  mechanic: 'MECHANIC',
  garage: 'MECHANIC',
  mechanicgarage: 'MECHANIC',
  trade: 'TRADE',
  other: 'OTHER',
};

const YES = new Set(['yes', 'y', 'true', '1']);
const NO = new Set(['no', 'n', 'false', '0']);

export type ConvertResult =
  { ok: true; content: string; package: SeedPackage } | { ok: false; errors: CsvError[] };

/** The package to send, or every problem found in the files. */
export function convertCsv(sources: readonly CsvSource[], shop: ShopData): ConvertResult {
  const errors: CsvError[] = [];
  const names = sources.map((s) => s.name).join(', ');
  if (shop.company.business_name.trim() === '') {
    errors.push({ file: names, row: null, column: null, code: 'COMPANY_NAME', params: {} });
  }

  const sheets = sources.map((s) => readSheet(s, errors));
  const rows = (kind: CsvKind): Row[] => sheets.flatMap((s) => (s.kind === kind ? s.rows : []));

  const supplierCodes = new Map<string, Row>();
  const suppliers = rows('suppliers').flatMap((r) => supplier(r, supplierCodes) ?? []);
  const customerCodes = new Map<string, Row>();
  const customers = rows('customers').flatMap((r) => customer(r, customerCodes) ?? []);
  const items = convertItems(rows('items'), shop, supplierCodes);

  if (errors.length > 0) {
    const order = new Map(sources.map((s, i) => [s.name, i]));
    const at = (e: CsvError): number => order.get(e.file) ?? -1;
    errors.sort((a, b) => at(a) - at(b) || (a.row ?? 0) - (b.row ?? 0));
    return { ok: false, errors };
  }

  const c = shop.company;
  const seed: SeedPackage = {
    format: SEED_FORMAT,
    version: SEED_VERSION,
    generated_from: `csv: ${names}`,
    company: {
      name: c.business_name,
      proprietor: c.proprietor,
      address1: c.address1,
      address2: c.address2,
      address3: c.address3,
      phone1: c.phone1,
      phone2: c.phone2,
      email: c.email,
      br_no: c.registration_no,
      tax_reg_no: c.tax_registration_no,
      tagline: c.tagline,
      footer: c.document_footer,
    },
    categories: items.categories,
    makes: items.makes,
    vehicle_brands: [],
    vehicle_models: [],
    countries: [],
    units: items.units,
    banks: [],
    suppliers,
    customers,
    mechanics: [],
    items: items.items,
    demo_users: [],
  };
  const content = JSON.stringify(seed);
  if (!fitsLimits(content)) {
    return {
      ok: false,
      errors: [{ file: names, row: null, column: null, code: 'PACKAGE_TOO_LARGE', params: {} }],
    };
  }
  return { ok: true, content, package: seed };
}

/** Whether the package fits the backend's limit, both as text and escaped inside the JSON request. */
export function fitsLimits(
  content: string,
  maxContent = MAX_CONTENT_BYTES,
  maxBody = MAX_BODY_BYTES,
): boolean {
  const bytes = new TextEncoder().encode(content).length;
  let escapes = 0;
  for (let i = 0; i < content.length; i++) {
    const c = content.charCodeAt(i);
    if (c === 34 || c === 92) escapes++;
  }
  return bytes <= maxContent && bytes + escapes <= maxBody;
}

// ---------------------------------------------------------------------------------------- rows

interface Sheet {
  kind: CsvKind;
  rows: Row[];
}

/** Check the headings and the shape of every row. Rows are read only when the headings are right. */
function readSheet(source: CsvSource, errors: CsvError[]): Sheet {
  const { name: file, kind, table } = source;
  const sheet: Sheet = { kind, rows: [] };
  const fail = (
    code: CsvErrorCode,
    row: number | null,
    column: string | null,
    params: Record<string, string | number> = {},
  ): void => void errors.push({ file, row, column, code, params });

  const headings = (table.records[0] ?? []).map((h) => h.trim());
  const columns = new Map<string, number>();
  const before = errors.length;
  headings.forEach((heading, index) => {
    if (heading === '') {
      // Spreadsheets often save empty columns on the right. One that holds data has no meaning.
      const at = table.records.findIndex((r) => (r[index] ?? '').trim() !== '');
      if (at >= 0) fail('NO_HEADING', at + 1, null, { number: index + 1 });
      return;
    }
    const found = fieldOf(kind, heading);
    if ('refused' in found) fail(found.refused, 1, heading);
    else if (columns.has(found.field)) {
      const other = headings[columns.get(found.field) ?? 0] ?? '';
      fail('REPEATED_COLUMN', 1, heading, { other });
    } else columns.set(found.field, index);
  });
  for (const c of CSV_COLUMNS[kind]) {
    if (c.required && !columns.has(c.field)) fail('MISSING_COLUMN', 1, c.heading);
  }
  if (errors.length > before) return sheet;

  table.records.forEach((cells, index) => {
    if (index === 0 || cells.every((v) => v.trim() === '')) return;
    const extra = cells.slice(headings.length).some((v) => v.trim() !== '');
    if (cells.length < headings.length || extra) {
      fail('CELL_COUNT', index + 1, null, { found: cells.length, expected: headings.length });
      return;
    }
    sheet.rows.push(new Row(source, index + 1, cells, headings, columns, errors));
  });
  if (sheet.rows.length === 0 && errors.length === before) fail('NO_ROWS', null, null);
  return sheet;
}

/** The value of a cell that was refused; its problem is already in the list. */
const BAD = Symbol('bad cell');
type Bad = typeof BAD;

/** One spreadsheet row: reads a cell as the type its column has and reports what cannot be read. */
class Row {
  constructor(
    private readonly source: CsvSource,
    readonly number: number,
    private readonly cells: readonly string[],
    private readonly headings: readonly string[],
    private readonly columns: ReadonlyMap<string, number>,
    private readonly errors: CsvError[],
  ) {}

  get file(): string {
    return this.source.name;
  }

  fail(field: string, code: CsvErrorCode, params: Record<string, string | number> = {}): Bad {
    const column = this.headings[this.columns.get(field) ?? -1] ?? null;
    this.errors.push({ file: this.file, row: this.number, column, code, params });
    return BAD;
  }

  /** The trimmed cell without any check; '' when the file has no such column. */
  raw(field: string): string {
    return (this.cells[this.columns.get(field) ?? -1] ?? '').trim();
  }

  /** The cell, unless the spreadsheet program damaged it. */
  text(field: string): string | Bad {
    const value = this.raw(field);
    if (/^#(N\/A|REF!|VALUE!|DIV\/0!|NAME\?|NUM!|NULL!|#+)$/i.test(value)) {
      return this.fail(field, 'SPREADSHEET_ERROR', { value });
    }
    // A long number (a barcode, a phone number) saved as 4.79E+12 has lost its digits.
    if (/^\d+([.,]\d+)?E\+\d+$/i.test(value)) return this.fail(field, 'SCIENTIFIC', { value });
    if (/[\r\n\t]/.test(value)) return this.fail(field, 'LINE_BREAK');
    return value;
  }

  required(field: string): string | Bad {
    const value = this.text(field);
    return value === '' ? this.fail(field, 'REQUIRED') : value;
  }

  yesNo(field: string, blank: boolean): boolean | Bad {
    const value = this.text(field);
    if (value === BAD) return BAD;
    if (value === '') return blank;
    const v = value.toLowerCase();
    if (YES.has(v)) return true;
    if (NO.has(v)) return false;
    return this.fail(field, 'INVALID_YES_NO', { value });
  }

  days(field: string, blank: number): number | Bad {
    const value = this.text(field);
    if (value === BAD) return BAD;
    if (value === '') return blank;
    return /^\d{1,4}$/.test(value) ? Number(value) : this.fail(field, 'INVALID_DAYS', { value });
  }

  /** A decimal number read from its digits, never through floating point. '' gives null. */
  decimal(
    field: string,
    parse: (text: string) => ParseResult,
    decimals: number,
  ): number | null | Bad {
    const value = this.text(field);
    if (value === BAD) return BAD;
    if (value === '') return null;
    // Files with `;` between the cells come from places where `,` can be the decimal sign, so
    // 1,250 and 1.250 can each be a thousand or one and a quarter.
    if (this.source.table.delimiter === ';' && /^[^.,]*[.,]\d{3}$/.test(value)) {
      return this.fail(field, 'AMBIGUOUS_NUMBER', { value });
    }
    const parsed = parse(value);
    if (parsed.ok) return parsed.value;
    if (parsed.reason === 'negative') return this.fail(field, 'NEGATIVE', { value });
    if (parsed.reason === 'too_many_decimals') {
      return this.fail(field, 'TOO_MANY_DECIMALS', { value, max: decimals });
    }
    return this.fail(field, 'INVALID_NUMBER', { value });
  }

  money(field: string): number | null | Bad {
    return this.decimal(field, (s) => parseMoney(s), 2);
  }

  percent(field: string): number | null | Bad {
    return this.decimal(field, (s) => parsePct(s), 2);
  }

  /** A quantity in thousandths; `whole` units take no part quantities. */
  qty(field: string, whole: boolean): number | null | Bad {
    const value = this.decimal(field, (s) => parseQty(s), 3);
    if (typeof value === 'number' && whole && value % 1000 !== 0) {
      return this.fail(field, 'WHOLE_UNIT', { value: this.raw(field) });
    }
    return value;
  }

  /** A business code in its stored form (trimmed, upper-case), unique over all files of the kind. */
  code(seen: Map<string, Row>, pattern: RegExp, invalid: CsvErrorCode): string | Bad {
    const value = this.required('code');
    if (value === BAD) return BAD;
    const code = value.toUpperCase();
    if (!pattern.test(code)) return this.fail('code', invalid, { value });
    const first = seen.get(code);
    if (first) {
      return this.fail('code', 'DUPLICATE_CODE', {
        value: code,
        file: first.file,
        row: first.number,
      });
    }
    seen.set(code, this);
    return code;
  }
}

/** The record when no cell was refused, else null (every problem is already in the list). */
function complete<T extends object>(values: { [K in keyof T]: T[K] | Bad }): T | null {
  return Object.values(values).includes(BAD) ? null : (values as T);
}

/** A blank optional number is 0; a refused cell stays refused. */
const orZero = (v: number | null | Bad): number | Bad => v ?? 0;

// ------------------------------------------------------------------------------------- parties

const PARTY_CODE = /^[A-Z0-9.-]{1,20}$/;
const ITEM_CODE = /^[A-Z0-9 .-]{1,20}$/;
const REF_CODE = /^[A-Z0-9-]{1,10}$/;

function supplier(r: Row, seen: Map<string, Row>): SeedSupplier | null {
  const code = r.code(seen, PARTY_CODE, 'INVALID_PARTY_CODE');
  const shortName = r.text('short_name');
  return complete<SeedSupplier>({
    code,
    name: r.required('name'),
    // Same default as a supplier entered by hand: the first 8 characters of the code.
    short_name: shortName === '' && code !== BAD ? code.slice(0, 8) : shortName,
    city: r.text('city'),
    mobile: r.text('mobile'),
    terms_days: r.days('terms_days', DEFAULT_TERMS_DAYS),
    is_active: r.yesNo('active', true),
    address1: r.text('address1'),
    address2: r.text('address2'),
    address3: r.text('address3'),
    phone: r.text('phone'),
  });
}

function customer(r: Row, seen: Map<string, Row>): SeedCustomer | null {
  return complete<SeedCustomer>({
    code: r.code(seen, PARTY_CODE, 'INVALID_PARTY_CODE'),
    name: r.required('name'),
    address1: r.text('address1'),
    address2: r.text('address2'),
    address3: r.text('address3'),
    city: r.text('city'),
    mobile: r.text('mobile'),
    phone: r.text('phone'),
    group: customerGroup(r),
    credit_limit: orZero(r.money('credit_limit')),
    credit_days: r.days('credit_days', 0),
    on_hold: r.yesNo('on_hold', false),
    is_active: r.yesNo('active', true),
    contact_person: r.text('contact_person'),
    email: r.text('email'),
  });
}

function customerGroup(r: Row): CustomerGroup | Bad {
  const value = r.text('group');
  if (value === BAD) return BAD;
  if (value === '') return 'RETAIL';
  const key = nameKey(value);
  return Object.hasOwn(GROUPS, key)
    ? (GROUPS[key] as CustomerGroup)
    : r.fail('group', 'INVALID_GROUP', { value });
}

// --------------------------------------------------------------------------------------- items

/** `name_key` of sl-domain: letters and digits only, lower-case. Equal keys are the same name. */
export function nameKey(name: string): string {
  return (name.match(/[\p{Alphabetic}\p{N}]/gu) ?? []).map((c) => c.toLowerCase()).join('');
}

/** The check digit of the first 12 digits of an EAN-13 barcode. */
export function ean13CheckDigit(digits: string): number {
  let sum = 0;
  for (let i = 0; i < 12; i++) sum += (digits.charCodeAt(i) - 48) * (i % 2 === 0 ? 1 : 3);
  return (10 - (sum % 10)) % 10;
}

interface CategoryUse {
  name: string;
  margin: number;
  /** The shop's code, or the one a row gives; null until one is made. */
  code: string | null;
}

interface ItemLists {
  items: SeedItem[];
  categories: SeedCategory[];
  makes: string[];
  units: SeedUnit[];
}

function convertItems(
  rows: readonly Row[],
  shop: ShopData,
  suppliers: ReadonlyMap<string, Row>,
): ItemLists {
  const categories = new CategoryBook(shop.categories);
  const makes = new MakeBook(shop.makes);
  const units = new UnitBook(shop.units, rows);
  const codes = new Map<string, Row>();
  const barcodes = new Map<string, Row>();
  const drafts: { item: SeedItem; category: CategoryUse }[] = [];

  for (const r of rows) {
    const category = categories.use(r);
    const unit = units.use(r);
    // With an unknown unit the quantities are still read, only not held to whole numbers.
    const whole = unit !== BAD && !unit.allows_decimal;
    const price = r.required('selling_price') === BAD ? BAD : r.money('selling_price');
    const item = complete<SeedItem>({
      code: r.code(codes, ITEM_CODE, 'INVALID_ITEM_CODE'),
      part_no: r.text('part_no'),
      description: description(r),
      category: category === BAD ? BAD : '',
      make: makes.use(r),
      unit: unit === BAD ? BAD : unit.code,
      is_stock: r.yesNo('is_stock', true),
      bin_location: r.text('bin'),
      selling_price: orZero(price),
      min_price: minPrice(r, price),
      last_cost: orZero(r.money('last_cost')),
      margin_bp: orZero(r.percent('margin')),
      last_supplier_discount_bp: orZero(r.percent('supplier_discount')),
      reorder_level: orZero(r.qty('reorder_level', whole)),
      reorder_qty: orZero(r.qty('reorder_qty', whole)),
      preferred_supplier: preferredSupplier(r, suppliers),
      barcodes: barcodeList(r, barcodes),
      fitments: [],
      equivalents: [],
      is_active: r.yesNo('active', true),
    });
    if (item && category !== BAD) drafts.push({ item, category });
  }

  const list = categories.finish();
  return {
    // Category codes are final only after every row was read.
    items: drafts.map(({ item, category }) => ({ ...item, category: category.code ?? '' })),
    categories: list,
    makes: makes.names(),
    units: units.list(),
  };
}

function description(r: Row): string | Bad {
  const value = r.required('description');
  if (value === BAD) return BAD;
  const length = [...value].length;
  return length > MAX_DESCRIPTION
    ? r.fail('description', 'TOO_LONG', { length, max: MAX_DESCRIPTION })
    : value;
}

function minPrice(r: Row, price: number | null | Bad): number | null | Bad {
  const min = r.money('min_price');
  if (typeof min === 'number' && typeof price === 'number' && min > price) {
    return r.fail('min_price', 'MIN_ABOVE_PRICE', { value: r.raw('min_price') });
  }
  return min;
}

/** A package can only name suppliers it holds, so the supplier's row must be in a chosen file. */
function preferredSupplier(r: Row, suppliers: ReadonlyMap<string, Row>): string | null | Bad {
  const value = r.text('supplier');
  if (value === BAD) return BAD;
  if (value === '') return null;
  const code = value.toUpperCase();
  return suppliers.has(code) ? code : r.fail('supplier', 'UNKNOWN_SUPPLIER', { value });
}

/** One barcode, or several with `|` between them, in the form the backend stores. */
function barcodeList(r: Row, seen: Map<string, Row>): string[] | Bad {
  const value = r.text('barcode');
  if (value === BAD) return BAD;
  if (value === '') return [];
  const out: string[] = [];
  let bad = false;
  for (const part of value.split('|')) {
    const text = part.trim();
    const code = text.replace(/[^A-Za-z0-9]/g, '').toUpperCase();
    if (code === '' || !/^[\x20-\x7e]+$/.test(text)) {
      r.fail('barcode', 'INVALID_BARCODE', { value: text });
      bad = true;
      continue;
    }
    if (/^\d{13}$/.test(code) && ean13CheckDigit(code) !== Number(code[12])) {
      r.fail('barcode', 'EAN13_CHECK', { value: text });
      bad = true;
      continue;
    }
    const first = seen.get(code);
    if (first) {
      r.fail('barcode', 'DUPLICATE_BARCODE', { value: text, file: first.file, row: first.number });
      bad = true;
      continue;
    }
    seen.set(code, r);
    out.push(code);
  }
  return bad ? BAD : out;
}

/** A category or make name as the app stores new ones: single spaces, upper-case (F03-BR-001). */
function refName(r: Row, field: string): { name: string; key: string } | '' | Bad {
  const value = r.text(field);
  if (value === BAD) return BAD;
  if (value === '') return '';
  const name = value.split(/\s+/).join(' ').toUpperCase();
  const key = nameKey(name);
  if (key === '') return r.fail(field, 'INVALID_NAME', { value });
  return { name, key };
}

/** A new name must fit the app's own limit; it is never cut. */
function checkNewName(r: Row, field: string, name: string): boolean {
  const length = [...name].length;
  if (length <= MAX_REF_NAME) return true;
  r.fail(field, 'TOO_LONG', { length, max: MAX_REF_NAME });
  return false;
}

class CategoryBook {
  private readonly byKey = new Map<string, RefListEntry>();
  private readonly byCode = new Map<string, RefListEntry>();
  /** Which category (by name key) holds each short code. */
  private readonly owners = new Map<string, string>();
  private readonly used = new Map<string, CategoryUse>();

  constructor(existing: readonly RefListEntry[]) {
    for (const e of existing) {
      this.byKey.set(nameKey(e.name), e);
      if (!e.short_code) continue;
      this.byCode.set(e.short_code.toUpperCase(), e);
      this.owners.set(e.short_code, nameKey(e.name));
    }
  }

  use(r: Row): CategoryUse | Bad {
    if (r.required('category') === BAD) return BAD;
    const wanted = refName(r, 'category');
    if (wanted === BAD || wanted === '') return BAD;
    // The shop's category by name, else by its short code.
    const existing = this.byKey.get(wanted.key) ?? this.byCode.get(wanted.name);
    if (existing && !existing.is_active) {
      return r.fail('category', 'INACTIVE', { value: existing.name });
    }
    const key = existing ? nameKey(existing.name) : wanted.key;
    let use = this.used.get(key);
    if (!use) {
      if (!existing && !checkNewName(r, 'category', wanted.name)) return BAD;
      use = {
        name: existing?.name ?? wanted.name,
        margin: existing?.default_margin_bp ?? 0,
        code: existing?.short_code || null,
      };
      this.used.set(key, use);
    }
    return this.giveCode(r, key, use) ? use : BAD;
  }

  /** Take the short code a row gives, when it agrees with the shop and the rows before it. */
  private giveCode(r: Row, key: string, use: CategoryUse): boolean {
    const value = r.text('category_code');
    if (value === BAD) return false;
    if (value === '') return true;
    const code = value.toUpperCase();
    if (use.code !== null) {
      if (use.code.toUpperCase() === code) return true;
      r.fail('category_code', 'CATEGORY_CODE_CONFLICT', { name: use.name, code: use.code, value });
      return false;
    }
    if (!REF_CODE.test(code)) {
      r.fail('category_code', 'INVALID_CATEGORY_CODE', { value });
      return false;
    }
    const owner = this.owners.get(code);
    if (owner !== undefined && owner !== key) {
      const name = this.used.get(owner)?.name ?? this.byKey.get(owner)?.name ?? owner;
      r.fail('category_code', 'CATEGORY_CODE_USED', { value: code, name });
      return false;
    }
    use.code = code;
    this.owners.set(code, key);
    return true;
  }

  /** Every category in use. One without a short code gets one made from its name. */
  finish(): SeedCategory[] {
    const next = new Map<string, number>();
    for (const [key, use] of this.used) {
      if (use.code !== null) continue;
      const base = use.name.replace(/[^A-Z0-9]/gi, '').toUpperCase();
      const stem = base.slice(0, MAX_REF_CODE) || 'CAT';
      let code = stem;
      let n = next.get(stem) ?? 1;
      while (this.owners.has(code)) {
        n++;
        const suffix = `-${n}`;
        code = stem.slice(0, MAX_REF_CODE - suffix.length) + suffix;
      }
      next.set(stem, n);
      use.code = code;
      this.owners.set(code, key);
    }
    return [...this.used.values()].map((u) => ({
      short_code: u.code ?? '',
      name: u.name,
      default_margin_bp: u.margin,
    }));
  }
}

class MakeBook {
  private readonly existing: ReadonlyMap<string, RefListEntry>;
  private readonly used = new Map<string, string>();

  constructor(existing: readonly RefListEntry[]) {
    this.existing = new Map(existing.map((e) => [nameKey(e.name), e]));
  }

  use(r: Row): string | null | Bad {
    const wanted = refName(r, 'make');
    if (wanted === BAD) return BAD;
    if (wanted === '') return null;
    const known = this.used.get(wanted.key);
    if (known !== undefined) return known;
    const existing = this.existing.get(wanted.key);
    if (existing && !existing.is_active)
      return r.fail('make', 'INACTIVE', { value: existing.name });
    if (!existing && !checkNewName(r, 'make', wanted.name)) return BAD;
    const name = existing?.name ?? wanted.name;
    this.used.set(wanted.key, name);
    return name;
  }

  names(): string[] {
    return [...this.used.values()];
  }
}

class UnitBook {
  private readonly byCode = new Map<string, RefListEntry>();
  private readonly byName = new Map<string, RefListEntry>();
  private readonly used = new Map<string, SeedUnit>();
  /** New units: whether a row says they allow decimals (any row of the unit may say it). */
  private readonly declared = new Map<string, boolean>();
  private readonly known: string;

  constructor(existing: readonly RefListEntry[], rows: readonly Row[]) {
    for (const e of existing) {
      if (!e.code) continue;
      this.byCode.set(e.code.toUpperCase(), e);
      this.byName.set(nameKey(e.name), e);
    }
    this.known = existing.flatMap((e) => (e.code && e.is_active ? [e.code] : [])).join(', ');
    for (const r of rows) {
      const code = r.raw('unit').toUpperCase();
      const flag = r.raw('unit_decimals').toLowerCase();
      if (!this.declared.has(code) && (YES.has(flag) || NO.has(flag))) {
        this.declared.set(code, YES.has(flag));
      }
    }
  }

  use(r: Row): SeedUnit | Bad {
    const value = r.required('unit');
    if (value === BAD) return BAD;
    const code = value.toUpperCase();
    const existing = this.byCode.get(code) ?? this.byName.get(nameKey(value));
    if (existing && !existing.is_active)
      return r.fail('unit', 'INACTIVE', { value: existing.name });
    const key = existing?.code ?? code;
    let unit = this.used.get(key);
    if (!unit) {
      if (!existing && !REF_CODE.test(code)) return r.fail('unit', 'INVALID_UNIT_CODE', { value });
      const allows = existing ? existing.allows_decimal === true : this.declared.get(code);
      if (allows === undefined) return r.fail('unit', 'UNKNOWN_UNIT', { value, known: this.known });
      unit = { code: key, name: existing?.name ?? code, allows_decimal: allows };
      this.used.set(key, unit);
    }
    const flag = r.yesNo('unit_decimals', unit.allows_decimal);
    if (flag === BAD) return BAD;
    if (flag !== unit.allows_decimal) {
      return r.fail('unit_decimals', 'UNIT_DECIMALS_CONFLICT', { unit: unit.code });
    }
    return unit;
  }

  list(): SeedUnit[] {
    return [...this.used.values()];
  }
}
