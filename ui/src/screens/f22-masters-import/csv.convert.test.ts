// Spreadsheets to a `storeline-seed` v1 package: every field, every refusal, the shop's own values
// kept, and the shape checked against fixtures/seed/schema.json.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { CompanyProfile, RefListEntry } from '../../lib/api/types';
import en from '../../lib/i18n/en.json';
import { parseCsv } from './csv';
import {
  CSV_COLUMNS,
  CSV_KINDS,
  type CsvKind,
  detectKind,
  headingScore,
  templateCsv,
} from './csv.columns';
import {
  type CsvSource,
  type SeedPackage,
  type ShopData,
  convertCsv,
  ean13CheckDigit,
  fitsLimits,
  nameKey,
} from './csv.convert';

const COMPANY: CompanyProfile = {
  business_name: 'Test Shop',
  proprietor: 'Owner',
  address1: '1 Test Road',
  address2: '',
  address3: '',
  phone1: '011 555 0000',
  phone2: '',
  email: '',
  registration_no: 'BR1',
  tax_registration_no: 'TX1',
  tagline: '',
  document_footer: 'Thank you',
};

function entry(over: Partial<RefListEntry> & Pick<RefListEntry, 'kind' | 'name'>): RefListEntry {
  return {
    id: 1,
    code: null,
    allows_decimal: null,
    is_active: true,
    parent_id: null,
    default_margin_bp: null,
    short_code: null,
    brand_id: null,
    brand_name: null,
    vehicle_type: null,
    row_version: 1,
    ...over,
  };
}

const SHOP: ShopData = {
  company: COMPANY,
  units: [
    entry({ kind: 'UNIT', code: 'PCS', name: 'Pieces', allows_decimal: false }),
    entry({ kind: 'UNIT', code: 'L', name: 'Litre', allows_decimal: true }),
    entry({ kind: 'UNIT', code: 'OLD', name: 'Old', allows_decimal: false, is_active: false }),
  ],
  categories: [
    entry({ kind: 'CATEGORY', name: 'BRAKE PARTS', short_code: 'BRK', default_margin_bp: 2500 }),
  ],
  makes: [entry({ kind: 'MAKE', name: 'Acme Co.' })],
};

function source(kind: CsvKind, text: string, name = `${kind}.csv`): CsvSource {
  return { name, kind, table: parseCsv(text, headingScore) };
}

function convert(...sources: CsvSource[]) {
  return convertCsv(sources, SHOP);
}

function ok(...sources: CsvSource[]): SeedPackage {
  const result = convert(...sources);
  if (!result.ok) throw new Error(JSON.stringify(result.errors));
  return result.package;
}

/** `row column code` of every problem. */
function problems(...sources: CsvSource[]): string[] {
  const result = convert(...sources);
  if (result.ok) throw new Error('converted without errors');
  return result.errors.map((e) => `${e.row ?? '-'} ${e.column ?? '-'} ${e.code}`);
}

const HEAD = 'Code,Description,Category,Unit,Selling price';
/** An items file: the required columns plus more, one row per value list. */
const items = (extra: string, ...rows: string[]) =>
  source('items', [extra ? `${HEAD},${extra}` : HEAD, ...rows].join('\n'));
/** One good item with one more column. */
const withCell = (heading: string, value: string, unit = 'PCS') =>
  items(heading, `A1,Pad,Brakes,${unit},100,${value}`);

describe('the package', () => {
  const all = [
    source(
      'items',
      `Code,Part no,Description,Category,Make,Unit,Selling price,Min price,Cost,Margin %,Supplier discount %,Reorder level,Reorder qty,Supplier code,Barcode,Bin,Stock item,Active
a1 x,P-9,"Pad, front",brake parts,ACME CO,pcs,"1,250.50",1200,Rs 900.5,12.5%,5,2,10,s1,4006381333931|abc-1,A-1,yes,no`,
    ),
    source(
      'customers',
      `Code,Name,Contact person,Address,Address 2,Address 3,City,Mobile,Phone,Email,Group,Credit limit,Credit days,On hold,Active
c1,One,Ann,Road 1,Road 2,Road 3,Town,077 555 0101,011 555 0101,a@example.com,Mechanic / Garage,"50,000",30,Yes,Yes`,
    ),
    source('suppliers', 'Code,Name,City\ns1,First Supplier,Town\nlong-code-01,Second,'),
  ];

  it('carries every column, in cents, basis points and thousandths', () => {
    const pkg = ok(...all);
    expect(pkg.items).toEqual([
      {
        code: 'A1 X',
        part_no: 'P-9',
        description: 'Pad, front',
        category: 'BRK',
        make: 'Acme Co.',
        unit: 'PCS',
        is_stock: true,
        bin_location: 'A-1',
        selling_price: 125_050,
        min_price: 120_000,
        last_cost: 90_050,
        margin_bp: 1250,
        last_supplier_discount_bp: 500,
        reorder_level: 2000,
        reorder_qty: 10_000,
        preferred_supplier: 'S1',
        barcodes: ['4006381333931', 'ABC1'],
        fitments: [],
        equivalents: [],
        is_active: false,
      },
    ]);
    expect(pkg.customers[0]).toEqual({
      code: 'C1',
      name: 'One',
      contact_person: 'Ann',
      address1: 'Road 1',
      address2: 'Road 2',
      address3: 'Road 3',
      city: 'Town',
      mobile: '077 555 0101',
      phone: '011 555 0101',
      email: 'a@example.com',
      group: 'MECHANIC',
      credit_limit: 5_000_000,
      credit_days: 30,
      on_hold: true,
      is_active: true,
    });
    expect(pkg.suppliers.map((s) => [s.code, s.short_name, s.terms_days])).toEqual([
      ['S1', 'S1', 30],
      ['LONG-CODE-01', 'LONG-COD', 30],
    ]);
  });

  it('sends back the company, units, categories and makes of the shop unchanged, and no users', () => {
    const pkg = ok(...all);
    expect(pkg.company).toEqual({
      name: 'Test Shop',
      proprietor: 'Owner',
      address1: '1 Test Road',
      address2: '',
      address3: '',
      phone1: '011 555 0000',
      phone2: '',
      email: '',
      br_no: 'BR1',
      tax_reg_no: 'TX1',
      tagline: '',
      footer: 'Thank you',
    });
    expect(pkg.categories).toEqual([
      { short_code: 'BRK', name: 'BRAKE PARTS', default_margin_bp: 2500 },
    ]);
    expect(pkg.units).toEqual([{ code: 'PCS', name: 'Pieces', allows_decimal: false }]);
    expect(pkg.makes).toEqual(['Acme Co.']);
    expect(pkg.demo_users).toEqual([]);
  });

  it('matches fixtures/seed/schema.json field by field', () => {
    const root = JSON.parse(
      readFileSync(join(__dirname, '../../../../fixtures/seed/schema.json'), 'utf8'),
    ) as Schema;
    const seen: string[] = [];
    walk(root, root, JSON.parse(JSON.stringify(ok(...all))), '$', seen);
    expect(seen).toEqual([]);
  });

  it('is the package the backend test imports (fixtures/seed/csv-import.v1.json)', async () => {
    // crates/sl-app/tests/masters_import.rs imports this file, so both sides agree on the format.
    await expect(`${JSON.stringify(ok(...all), null, 2)}\n`).toMatchFileSnapshot(
      join(__dirname, '../../../../fixtures/seed/csv-import.v1.json'),
    );
  });

  it('needs the shop name, because the import writes it', () => {
    const result = convertCsv([items('', 'A1,Pad,Brakes,PCS,1')], {
      ...SHOP,
      company: { ...COMPANY, business_name: ' ' },
    });
    expect(!result.ok && result.errors.map((e) => e.code)).toEqual(['COMPANY_NAME']);
  });
});

interface Schema {
  $ref?: string;
  properties?: Record<string, Schema>;
  required?: string[];
  items?: Schema;
  type?: string | string[];
  enum?: unknown[];
  const?: unknown;
  minLength?: number;
  maxLength?: number;
  pattern?: string;
  minimum?: number;
  maximum?: number;
  [key: string]: unknown;
}

function typeOf(value: unknown): string {
  if (value === null) return 'null';
  if (Array.isArray(value)) return 'array';
  return Number.isInteger(value) ? 'integer' : typeof value;
}

/** Everything in a value that breaks the schema: unknown and missing fields, types and ranges. */
function walk(schema: Schema, root: Schema, value: unknown, path: string, out: string[]): void {
  if (schema.$ref) {
    let def: unknown = root;
    for (const part of schema.$ref.replace('#/', '').split('/')) {
      def = (def as Record<string, unknown>)[part];
    }
    return walk(def as Schema, root, value, path, out);
  }
  const bad =
    (schema.type !== undefined && ![schema.type].flat().includes(typeOf(value))) ||
    (schema.enum !== undefined && !schema.enum.includes(value)) ||
    (schema.const !== undefined && schema.const !== value) ||
    (typeof value === 'string' &&
      (value.length < (schema.minLength ?? 0) ||
        value.length > (schema.maxLength ?? Infinity) ||
        !new RegExp(schema.pattern ?? '', 'u').test(value))) ||
    (typeof value === 'number' &&
      (value < (schema.minimum ?? -Infinity) || value > (schema.maximum ?? Infinity)));
  if (bad) out.push(`${path} = ${JSON.stringify(value)}`);
  if (Array.isArray(value)) {
    value.forEach((v, i) => walk(schema.items ?? {}, root, v, `${path}[${i}]`, out));
  } else if (value !== null && typeof value === 'object') {
    for (const [key, v] of Object.entries(value)) {
      const sub = schema.properties?.[key];
      if (sub) walk(sub, root, v, `${path}.${key}`, out);
      else out.push(`${path}.${key} unknown`);
    }
    for (const key of schema.required ?? []) {
      if (!(key in value)) out.push(`${path}.${key} missing`);
    }
  }
}

describe('numbers', () => {
  const price = (text: string) =>
    ok(items('', `A1,Pad,Brakes,PCS,${text}`)).items[0]?.selling_price;

  it('reads money by its digits', () => {
    expect(price('"1,250.50"')).toBe(125_050);
    expect(price('1250.5')).toBe(125_050);
    expect(price('Rs 1250')).toBe(125_000);
    expect(price('0')).toBe(0);
    expect(price('.29')).toBe(29);
    // 1.15 and 8.2 are not exact in floating point.
    expect(price('1.15')).toBe(115);
    expect(price('90071992547409.91')).toBe(Number.MAX_SAFE_INTEGER);
  });

  it.each([
    ['12.345', 'TOO_MANY_DECIMALS'],
    ['"1250,50"', 'INVALID_NUMBER'],
    ['"12,50.00"', 'INVALID_NUMBER'],
    ['1 250', 'INVALID_NUMBER'],
    ['-5', 'NEGATIVE'],
    ['(5)', 'INVALID_NUMBER'],
    ['abc', 'INVALID_NUMBER'],
    ['1.2E+05', 'SCIENTIFIC'],
    ['#N/A', 'SPREADSHEET_ERROR'],
    ['########', 'SPREADSHEET_ERROR'],
    ['90071992547409.92', 'INVALID_NUMBER'],
    ['', 'REQUIRED'],
  ])('refuses the price %s', (text, code) => {
    expect(problems(items('', `A1,Pad,Brakes,PCS,${text}`))).toEqual([`2 Selling price ${code}`]);
  });

  it('refuses a value with two readings in a semicolon file', () => {
    const file = (v: string) =>
      source('items', `${HEAD.replaceAll(',', ';')};Reorder level\nA1;Pad;Brakes;L;${v}`);
    expect(ok(file('1,250.50;1.5')).items[0]).toMatchObject({
      selling_price: 125_050,
      reorder_level: 1500,
    });
    expect(problems(file('1,250;1.250'))).toEqual([
      '2 Selling price AMBIGUOUS_NUMBER',
      '2 Reorder level AMBIGUOUS_NUMBER',
    ]);
  });

  it('holds a whole unit to whole quantities', () => {
    expect(ok(withCell('Reorder level', '2.0')).items[0]?.reorder_level).toBe(2000);
    expect(ok(withCell('Reorder level', '2.5', 'L')).items[0]?.reorder_level).toBe(2500);
    expect(problems(withCell('Reorder level', '2.5'))).toEqual(['2 Reorder level WHOLE_UNIT']);
    expect(problems(withCell('Reorder qty', '1.2345', 'L'))).toEqual([
      '2 Reorder qty TOO_MANY_DECIMALS',
    ]);
  });

  it('keeps the minimum price at or below the selling price', () => {
    expect(ok(withCell('Min price', '100')).items[0]?.min_price).toBe(10_000);
    expect(ok(withCell('Min price', '')).items[0]?.min_price).toBeNull();
    expect(problems(withCell('Min price', '100.01'))).toEqual(['2 Min price MIN_ABOVE_PRICE']);
  });
});

describe('codes, text and yes or no', () => {
  it('refuses a repeated code, also across files and in another case', () => {
    expect(problems(items('', 'A1,Pad,Brakes,PCS,1', 'a1,Pad,Brakes,PCS,1'))).toEqual([
      '3 Code DUPLICATE_CODE',
    ]);
    const result = convert(
      source('suppliers', 'Code,Name\nS1,One', 'one.csv'),
      source('suppliers', 'Code,Name\nS1,Two', 'two.csv'),
    );
    expect(!result.ok && result.errors[0]).toMatchObject({
      file: 'two.csv',
      row: 2,
      code: 'DUPLICATE_CODE',
      params: { value: 'S1', file: 'one.csv', row: 2 },
    });
  });

  it('checks the characters and length of codes', () => {
    expect(problems(items('', 'A_1,Pad,Brakes,PCS,1'))).toEqual(['2 Code INVALID_ITEM_CODE']);
    expect(problems(items('', `${'A'.repeat(21)},Pad,Brakes,PCS,1`))).toEqual([
      '2 Code INVALID_ITEM_CODE',
    ]);
    expect(problems(source('customers', 'Code,Name\nC 1,One'))).toEqual([
      '2 Code INVALID_PARTY_CODE',
    ]);
  });

  it('never cuts a description, and refuses a line break in it', () => {
    expect(ok(items('', `A1,${'x'.repeat(80)},Brakes,PCS,1`)).items[0]?.description).toHaveLength(
      80,
    );
    expect(problems(items('', `A1,${'x'.repeat(81)},Brakes,PCS,1`))).toEqual([
      '2 Description TOO_LONG',
    ]);
    // The row after the line break keeps its spreadsheet number.
    expect(problems(items('', 'A1,"one\ntwo",Brakes,PCS,1', 'A2,,Brakes,PCS,1'))).toEqual([
      '2 Description LINE_BREAK',
      '3 Description REQUIRED',
    ]);
  });

  it('reads yes and no, and refuses anything else', () => {
    expect(ok(withCell('Stock item', 'N')).items[0]?.is_stock).toBe(false);
    expect(ok(withCell('Active', '')).items[0]?.is_active).toBe(true);
    expect(problems(withCell('Active', 'maybe'))).toEqual(['2 Active INVALID_YES_NO']);
  });

  it('refuses an unknown group and a number of days that is not one', () => {
    expect(problems(source('customers', 'Code,Name,Group,Credit days\nC1,One,VIP,30.5'))).toEqual([
      '2 Group INVALID_GROUP',
      '2 Credit days INVALID_DAYS',
    ]);
  });
});

describe('barcodes', () => {
  it('checks the EAN-13 check digit', () => {
    expect(ean13CheckDigit('400638133393')).toBe(1);
    expect(ok(withCell('Barcode', '400-6381333931')).items[0]?.barcodes).toEqual(['4006381333931']);
    expect(problems(withCell('Barcode', '4006381333932'))).toEqual(['2 Barcode EAN13_CHECK']);
  });

  it('refuses a barcode that lost its digits, one without letters or digits, and a repeat', () => {
    expect(problems(withCell('Barcode', '4.00638E+12'))).toEqual(['2 Barcode SCIENTIFIC']);
    expect(problems(withCell('Barcode', 'X1|--'))).toEqual(['2 Barcode INVALID_BARCODE']);
    expect(
      problems(items('Barcode', 'A1,Pad,Brakes,PCS,1,ab 1', 'A2,Pad,Brakes,PCS,1,AB-1')),
    ).toEqual(['3 Barcode DUPLICATE_BARCODE']);
  });
});

describe('categories, makes, units and suppliers of the items', () => {
  it('makes a new category once, whatever its case and punctuation, with a free short code', () => {
    const pkg = ok(
      items(
        'Category code',
        'A1,Pad,Oil & Filters,PCS,1,',
        'A2,Pad,OIL-&  filters,PCS,1,',
        'A3,Pad,Oil filters extra,PCS,1,',
        'A4,Pad,Brk,PCS,1,',
        'A5,Pad,Lamps,PCS,1,lmp',
      ),
    );
    expect(pkg.categories).toEqual([
      { short_code: 'OILFILTERS', name: 'OIL & FILTERS', default_margin_bp: 0 },
      { short_code: 'OILFILTE-2', name: 'OIL FILTERS EXTRA', default_margin_bp: 0 },
      { short_code: 'BRK', name: 'BRAKE PARTS', default_margin_bp: 2500 },
      { short_code: 'LMP', name: 'LAMPS', default_margin_bp: 0 },
    ]);
    expect(pkg.items.map((i) => i.category)).toEqual([
      'OILFILTERS',
      'OILFILTERS',
      'OILFILTE-2',
      'BRK',
      'LMP',
    ]);
  });

  it('refuses category codes that disagree or are taken', () => {
    expect(
      problems(
        items(
          'Category code',
          'A1,Pad,Brake parts,PCS,1,XYZ',
          'A2,Pad,Lamps,PCS,1,BRK',
          'A3,Pad,Bulbs,PCS,1,B U',
        ),
      ),
    ).toEqual([
      '2 Category code CATEGORY_CODE_CONFLICT',
      '3 Category code CATEGORY_CODE_USED',
      '4 Category code INVALID_CATEGORY_CODE',
    ]);
  });

  it('refuses names the lists cannot hold', () => {
    expect(problems(items('Make', `A1,Pad,--,PCS,1,${'m'.repeat(61)}`))).toEqual([
      '2 Category INVALID_NAME',
      '2 Make TOO_LONG',
    ]);
    expect(nameKey('Bajaj Genuine!')).toBe(nameKey('BAJAJ genuine'));
  });

  it('finds a unit by code or name; a new unit must say whether it takes decimals', () => {
    expect(ok(items('', 'A1,Pad,Brakes,pieces,1')).items[0]?.unit).toBe('PCS');
    expect(problems(items('', 'A1,Pad,Brakes,box,1', 'A2,Pad,Brakes,OLD,1'))).toEqual([
      '2 Unit UNKNOWN_UNIT',
      '3 Unit INACTIVE',
    ]);
    const pkg = ok(items('Unit allows decimals', 'A1,Pad,Brakes,box,1,', 'A2,Pad,Brakes,BOX,1,no'));
    expect(pkg.units).toEqual([{ code: 'BOX', name: 'BOX', allows_decimal: false }]);
    expect(problems(withCell('Unit allows decimals', 'yes'))).toEqual([
      '2 Unit allows decimals UNIT_DECIMALS_CONFLICT',
    ]);
  });

  it('needs the supplier of an item among the chosen files', () => {
    const file = withCell('Supplier', 's1');
    expect(problems(file)).toEqual(['2 Supplier UNKNOWN_SUPPLIER']);
    expect(ok(file, source('suppliers', 'Code,Name\nS1,One')).items[0]?.preferred_supplier).toBe(
      'S1',
    );
  });
});

describe('headings and rows', () => {
  it('refuses stock and balance columns with their own message, even when blank', () => {
    expect(problems(withCell('Opening stock', ''))).toEqual(['1 Opening stock STOCK_COLUMN']);
    expect(problems(withCell('Qty', '5'))).toEqual(['1 Qty STOCK_COLUMN']);
    for (const kind of ['customers', 'suppliers'] as const) {
      expect(problems(source(kind, 'Code,Name,Balance\nX1,One,5'))).toEqual([
        '1 Balance BALANCE_COLUMN',
      ]);
    }
  });

  it('refuses unknown, repeated, missing and unnamed columns', () => {
    expect(problems(source('items', 'Code,SKU,Name,Colour,Unit,Price,\nA,A,B,C,PCS,1,x'))).toEqual([
      '1 SKU REPEATED_COLUMN',
      '1 Colour UNKNOWN_COLUMN',
      '1 Category MISSING_COLUMN',
      '2 - NO_HEADING',
    ]);
  });

  it('refuses rows with too few or too many cells and skips blank rows and columns', () => {
    expect(problems(items('', 'A1,Pad', '', 'A2,Pad,Brakes,PCS,1,250'))).toEqual([
      '2 - CELL_COUNT',
      '4 - CELL_COUNT',
    ]);
    expect(ok(source('suppliers', 'Code,Name,,\nS1,One,,\n,,,\n')).suppliers).toHaveLength(1);
    expect(problems(source('suppliers', 'Code,Name\n\n'))).toEqual(['- - NO_ROWS']);
  });

  it('knows the kind of a file by its headings, or says that it does not', () => {
    expect(detectKind(['CODE', 'item name', 'Category', 'UOM', 'Price (Rs)'])).toBe('items');
    expect(detectKind(['Code', 'Name', 'Credit limit'])).toBe('customers');
    expect(detectKind(['Supplier code', 'Supplier name'])).toBe('suppliers');
    expect(detectKind(['Code', 'Name', 'Mobile'])).toBeNull();
    expect(detectKind(['x', 'y'])).toBeNull();
  });
});

describe('templates and messages', () => {
  it('every template is recognised and imports as it is, alone and together', () => {
    const files = CSV_KINDS.map((kind) => source(kind, templateCsv(kind).content));
    for (const f of files) {
      expect(detectKind(f.table.records[0] ?? [])).toBe(f.kind);
      ok(f);
    }
    const pkg = ok(...files);
    expect([pkg.items.length, pkg.customers.length, pkg.suppliers.length]).toEqual([1, 1, 1]);
  });

  it('no heading or alias names two columns of one kind', () => {
    for (const kind of CSV_KINDS) {
      const keys = CSV_COLUMNS[kind].flatMap((c) => [
        c.heading.toLowerCase().replace(/[^a-z0-9]/g, ''),
        ...(c.aliases ?? []),
      ]);
      expect(new Set(keys).size).toBe(keys.length);
    }
  });

  it('every error code has a message', () => {
    const text = ['csv.ts', 'csv.columns.ts', 'csv.convert.ts']
      .map((f) => readFileSync(join(__dirname, f), 'utf8'))
      .join('\n');
    const messages = en as Record<string, string>;
    const declared = /export type CsvErrorCode =([\s\S]*?);/.exec(text)?.[1] ?? '';
    const syntax = /export type CsvSyntaxCode =([\s\S]*?);/.exec(text)?.[1] ?? '';
    const codes = (s: string) => [...s.matchAll(/'([A-Z0-9_]+)'/g)].map((m) => m[1] ?? '');
    expect(codes(declared).length).toBeGreaterThan(30);
    expect(codes(declared).filter((c) => !messages[`masters.csv.error.${c}`])).toEqual([]);
    expect(codes(syntax).filter((c) => !messages[`masters.csv.syntax.${c}`])).toEqual([]);
  });
});

describe('size', () => {
  it('converts 20,000 items well inside the package limit', () => {
    const rows = Array.from(
      { length: 20_000 },
      (_, i) =>
        `ITEM-${i},PN-${i},"Example part number ${i}, with a longer text",Category ${i % 60},Make ${i % 40},PCS,"1,250.50",1200,900,25,5,10,B-${i},A-${i % 99}`,
    );
    const started = performance.now();
    const text = `Code,Part no,Description,Category,Make,Unit,Price,Min price,Cost,Margin,Reorder level,Reorder qty,Barcode,Bin\n${rows.join('\n')}`;
    const result = convert(source('items', text));
    const ms = performance.now() - started;
    expect(result.ok && result.package.items).toHaveLength(20_000);
    expect(result.ok && result.content.length).toBeLessThan(10 * 1024 * 1024);
    // Generous for a slow test machine; a quadratic step would take minutes.
    expect(ms).toBeLessThan(10_000);
  });

  it('counts UTF-8 bytes and the escapes of the request', () => {
    expect(fitsLimits('é', 2, 100)).toBe(true);
    expect(fitsLimits('é', 1, 100)).toBe(false);
    expect(fitsLimits('""', 2, 4)).toBe(true);
    expect(fitsLimits('""', 2, 3)).toBe(false);
  });
});
