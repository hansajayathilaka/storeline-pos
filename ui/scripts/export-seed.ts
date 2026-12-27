/**
 * Writes the master-data seed fixture from the deterministic mock builders
 * (backend plan §5).
 *
 *   pnpm -C ui seed:export           regenerate fixtures/seed/storeline-seed.v1.json
 *   pnpm -C ui seed:export --check   fail when the committed fixture is out of date
 *
 * Records refer to each other by business key, never by mock id. All data is
 * fictional; `assertAnonymised` refuses anything that looks like a real phone or NIC.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { COMPANY } from '../src/lib/api/mock/seed/company';
import { buildCustomers, buildSuppliers } from '../src/lib/api/mock/seed/customers';
import { buildItems, MARGIN_BP, V } from '../src/lib/api/mock/seed/items';
import { buildMechanics } from '../src/lib/api/mock/seed/mechanics';
import {
  buildRefData,
  CATEGORIES,
  MAKES,
  VEHICLE_MODELS,
} from '../src/lib/api/mock/seed/refdata';
import { SEED_USERS } from '../src/lib/api/mock/seed/users';

const OUT = fileURLToPath(new URL('../../fixtures/seed/storeline-seed.v1.json', import.meta.url));

/** Mock unit → backend unit code (the units seeded by migration 0004). */
const UNIT_CODES: Record<string, string> = {
  Nos: 'PCS',
  Set: 'SET',
  Pair: 'PAIR',
  L: 'L',
  m: 'M',
  Hr: 'HR',
};

const UNITS = [
  { code: 'PCS', name: 'Pieces', allows_decimal: false },
  { code: 'SET', name: 'Set', allows_decimal: false },
  { code: 'PAIR', name: 'Pair', allows_decimal: false },
  { code: 'L', name: 'Litre', allows_decimal: true },
  { code: 'M', name: 'Metre', allows_decimal: true },
  { code: 'KG', name: 'Kilogram', allows_decimal: true },
  { code: 'HR', name: 'Hour', allows_decimal: true },
];

/** Mock bank name → code and name of the bank seeded by migration 0004. */
const BANKS: Record<string, [code: string, name: string]> = {
  'Bank of Ceylon': ['BOC', 'Bank of Ceylon'],
  "People's Bank": ['PEOPLES', "People's Bank"],
  'Commercial Bank': ['COMBANK', 'Commercial Bank of Ceylon'],
  'Hatton National Bank': ['HNB', 'Hatton National Bank'],
  'Sampath Bank': ['SAMPATH', 'Sampath Bank'],
  'Seylan Bank': ['SEYLAN', 'Seylan Bank'],
  'Nations Trust Bank': ['NTB', 'Nations Trust Bank'],
  'DFCC Bank': ['DFCC', 'DFCC Bank'],
};

/** The mock has no countries of origin; a short reference list for the dev database. */
const COUNTRIES = ['China', 'India', 'Japan', 'Sri Lanka', 'Thailand'];

/** Labour lines carry this pseudo-make in the mock; the backend item has no make. */
const NO_MAKE = 'Workshop';

function must<T>(value: T | undefined, what: string): T {
  if (value === undefined) throw new Error(`seed export: unknown ${what}`);
  return value;
}

const upper = (s: string): string => s.toUpperCase();

function buildFixture(generatedFrom: string) {
  const refdata = buildRefData();
  const suppliers = buildSuppliers();
  // The date only affects opening stock movements, which are not exported (D5).
  const { items } = buildItems(suppliers.length, '2000-01-01');
  const supplierCode = new Map(suppliers.map((s) => [s.id, s.code]));
  const itemCode = new Map(items.map((i) => [i.id, i.code]));

  const modelCodes = new Map<string, string>(
    Object.values(V).map(([, short, brand, model]) => [`${brand}|${model}`, short]),
  );

  return {
    format: 'storeline-seed',
    version: 1,
    generated_from: generatedFrom,
    company: {
      name: COMPANY.business_name,
      proprietor: COMPANY.proprietor,
      address1: COMPANY.address1,
      address2: COMPANY.address2,
      address3: COMPANY.address3,
      phone1: COMPANY.phone1,
      phone2: COMPANY.phone2,
      email: COMPANY.email,
      br_no: COMPANY.registration_no,
      tax_reg_no: COMPANY.tax_registration_no,
      tagline: COMPANY.tagline,
      footer: COMPANY.document_footer,
    },
    categories: CATEGORIES.map((c) => ({
      short_code: c.code,
      name: upper(c.name),
      default_margin_bp: must(MARGIN_BP[c.code], `margin for category ${c.code}`),
    })),
    makes: MAKES.map(upper),
    vehicle_brands: [...new Set(VEHICLE_MODELS.map((m) => m.brand))],
    vehicle_models: VEHICLE_MODELS.map((m) => ({
      brand: m.brand,
      name: upper(m.model),
      short_code: must(modelCodes.get(`${m.brand}|${m.model}`), `model ${m.model}`),
      vehicle_type: m.kind === 'MOTORCYCLE' ? 'M' : 'T',
    })),
    countries: COUNTRIES,
    units: UNITS,
    banks: refdata.banks.map((name) => {
      const [code, fullName] = must(BANKS[name], `bank ${name}`);
      return { code, name: fullName };
    }),
    suppliers: suppliers.map((s) => ({
      code: s.code,
      name: s.name,
      // Printed on price tags: the first word of the name, at most 8 characters.
      short_name: upper(must(s.name.split(' ')[0], 'supplier name')).slice(0, 8),
      city: s.city,
      mobile: s.mobile,
      terms_days: s.terms_days,
      is_active: s.is_active,
    })),
    customers: buildCustomers().map((c) => ({
      code: c.code,
      name: c.name,
      address1: c.address1,
      address2: c.address2,
      address3: c.address3,
      city: c.city,
      mobile: c.mobile,
      phone: c.phone,
      group: c.group,
      credit_limit: c.credit_limit,
      credit_days: c.credit_days,
      on_hold: c.on_hold,
      is_active: c.is_active,
    })),
    mechanics: buildMechanics().map((m) => ({
      code: m.code,
      name: m.name,
      garage_name: m.garage_name,
      mobile: m.mobile,
      commission_rate_bp: m.commission_bp,
      is_active: m.is_active,
    })),
    items: items.map((i) => ({
      code: i.code,
      part_no: i.part_no,
      description: i.description,
      category: i.category,
      make: i.make === NO_MAKE ? null : upper(i.make),
      unit: must(UNIT_CODES[i.unit], `unit ${i.unit}`),
      is_stock: i.is_stock,
      bin_location: i.bin_location,
      selling_price: i.selling_price,
      min_price: i.min_price,
      last_cost: i.last_cost,
      margin_bp: i.margin_bp,
      last_supplier_discount_bp: i.last_supplier_discount_bp,
      reorder_level: i.reorder_level,
      reorder_qty: i.reorder_qty,
      preferred_supplier:
        i.preferred_supplier_id === null
          ? null
          : must(supplierCode.get(i.preferred_supplier_id), `supplier of ${i.code}`),
      barcodes: i.barcodes,
      fitments: i.fitments.map((f) =>
        f.is_universal
          ? { universal: true }
          : f.model === null
            ? { brand: f.brand }
            : { brand: f.brand, model: upper(f.model) },
      ),
      equivalents: i.equivalent_ids.map((id) => must(itemCode.get(id), `equivalent of ${i.code}`)),
      is_active: i.is_active,
    })),
    demo_users: SEED_USERS.map((u) => ({
      code: u.code,
      full_name: u.full_name,
      role: u.role,
      pin: u.secret,
    })),
  };
}

const PHONE = /^0\d{2} 555 \d{4}$/;
const NIC = /\b(\d{9}[VXvx]|(19|20)\d{10})\b/;

/** The fixture is committed to git, so it must hold fictional data only. */
function assertAnonymised(value: unknown, path = '$'): void {
  if (Array.isArray(value)) {
    value.forEach((v, i) => assertAnonymised(v, `${path}[${i}]`));
  } else if (value !== null && typeof value === 'object') {
    for (const [key, v] of Object.entries(value)) {
      if (/^(mobile|phone\d?)$/.test(key) && v !== '' && !PHONE.test(String(v))) {
        throw new Error(`seed export: ${path}.${key} is not a 555 number`);
      }
      if (/^nic(_|$)/i.test(key))
        throw new Error(`seed export: ${path}.${key}: NIC is not allowed`);
      assertAnonymised(v, `${path}.${key}`);
    }
  } else if (typeof value === 'string' && !path.includes('.barcodes[') && NIC.test(value)) {
    throw new Error(`seed export: ${path} looks like a NIC number`);
  }
}

function gitSha(): string {
  try {
    return execFileSync('git', ['rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim();
  } catch {
    return 'unknown';
  }
}

const serialise = (fixture: unknown): string => `${JSON.stringify(fixture, null, 2)}\n`;

const current = existsSync(OUT) ? readFileSync(OUT, 'utf8') : null;
const previousSource: string | undefined =
  current === null
    ? undefined
    : (JSON.parse(current) as { generated_from?: string }).generated_from;

// Unchanged data keeps its old `generated_from`, so a new commit alone is not a diff.
const unchanged = buildFixture(previousSource ?? '');
assertAnonymised(unchanged);
const upToDate = current === serialise(unchanged);

if (process.argv.includes('--check')) {
  if (!upToDate) {
    console.error('seed export: fixture is out of date; run `pnpm -C ui seed:export`');
    process.exit(1);
  }
  console.log('seed export: fixture is current');
} else if (upToDate) {
  console.log('seed export: fixture is already current');
} else {
  writeFileSync(OUT, serialise(buildFixture(`ui mock seed @ ${gitSha()}`)));
  console.log(`seed export: wrote ${OUT}`);
}
