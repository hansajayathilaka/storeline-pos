// The spreadsheet columns the Master import screen reads, per kind of file: headings, aliases, which
// are required, and the template files. Headings are a file format, not screen text, so they are not
// translated.
import { writeCsv } from './csv';

export type CsvKind = 'items' | 'customers' | 'suppliers';
export const CSV_KINDS: readonly CsvKind[] = ['items', 'customers', 'suppliers'];

export interface CsvColumn {
  field: string;
  /** The heading of the template file. */
  heading: string;
  required?: boolean;
  /** Other accepted headings, already in the form of `headingKey`. */
  aliases?: readonly string[];
  /** The template's invented example value. */
  example: string;
}

export const CSV_COLUMNS: Readonly<Record<CsvKind, readonly CsvColumn[]>> = {
  items: [
    {
      field: 'code',
      heading: 'Code',
      required: true,
      aliases: ['itemcode', 'itemno', 'sku', 'productcode'],
      example: 'EXAMPLE-01',
    },
    {
      field: 'part_no',
      heading: 'Part no',
      aliases: ['partnumber', 'partnum'],
      example: 'PN-1001',
    },
    {
      field: 'description',
      heading: 'Description',
      required: true,
      aliases: ['itemdescription', 'itemname', 'productname', 'name'],
      example: 'Example item, delete this row',
    },
    {
      field: 'category',
      heading: 'Category',
      required: true,
      aliases: ['categoryname', 'itemcategory'],
      example: 'EXAMPLE CATEGORY',
    },
    { field: 'category_code', heading: 'Category code', example: 'EXAMPLE' },
    {
      field: 'make',
      heading: 'Make',
      aliases: ['brand', 'manufacturer'],
      example: 'EXAMPLE MAKE',
    },
    {
      field: 'unit',
      heading: 'Unit',
      required: true,
      aliases: ['uom', 'unitofmeasure', 'unitcode'],
      example: 'PCS',
    },
    {
      field: 'unit_decimals',
      heading: 'Unit allows decimals',
      aliases: ['unitdecimals'],
      example: '',
    },
    {
      field: 'selling_price',
      heading: 'Selling price',
      required: true,
      aliases: ['price', 'saleprice', 'salesprice', 'retailprice'],
      example: '1250.50',
    },
    {
      field: 'min_price',
      heading: 'Minimum price',
      aliases: ['minprice', 'minimumsellingprice', 'minsellingprice'],
      example: '1200.00',
    },
    {
      field: 'last_cost',
      heading: 'Last cost',
      aliases: ['cost', 'costprice', 'purchaseprice', 'buyingprice'],
      example: '900.00',
    },
    {
      field: 'margin',
      heading: 'Margin %',
      aliases: ['marginpercent', 'marginpct'],
      example: '25',
    },
    {
      field: 'supplier_discount',
      heading: 'Supplier discount %',
      aliases: ['lastsupplierdiscount'],
      example: '',
    },
    {
      field: 'reorder_level',
      heading: 'Reorder level',
      aliases: ['reorderpoint'],
      example: '5',
    },
    {
      field: 'reorder_qty',
      heading: 'Reorder qty',
      aliases: ['reorderquantity'],
      example: '10',
    },
    {
      field: 'supplier',
      heading: 'Supplier code',
      aliases: ['preferredsupplier', 'preferredsuppliercode', 'supplier'],
      example: '',
    },
    {
      field: 'barcode',
      heading: 'Barcode',
      aliases: ['barcodes', 'ean', 'ean13', 'upc'],
      example: '4791234567891',
    },
    {
      field: 'bin',
      heading: 'Bin location',
      aliases: ['bin', 'location', 'shelf', 'rack'],
      example: 'A-01',
    },
    {
      field: 'is_stock',
      heading: 'Stock item',
      aliases: ['isstock', 'isstockitem', 'trackstock'],
      example: 'Yes',
    },
    { field: 'active', heading: 'Active', aliases: ['isactive'], example: 'Yes' },
  ],
  customers: [
    {
      field: 'code',
      heading: 'Code',
      required: true,
      aliases: ['customercode', 'customerno'],
      example: 'C0001',
    },
    {
      field: 'name',
      heading: 'Name',
      required: true,
      aliases: ['customername', 'customer'],
      example: 'Example Customer (delete this row)',
    },
    { field: 'contact_person', heading: 'Contact person', aliases: ['contact'], example: '' },
    { field: 'address1', heading: 'Address 1', aliases: ['address'], example: '1 Example Road' },
    { field: 'address2', heading: 'Address 2', example: '' },
    { field: 'address3', heading: 'Address 3', example: '' },
    { field: 'city', heading: 'City', aliases: ['town'], example: 'Exampletown' },
    {
      field: 'mobile',
      heading: 'Mobile',
      aliases: ['mobileno', 'mobilenumber'],
      example: '077 555 0101',
    },
    {
      field: 'phone',
      heading: 'Phone',
      aliases: ['phoneno', 'phonenumber', 'telephone', 'tel'],
      example: '011 555 0101',
    },
    { field: 'email', heading: 'Email', aliases: ['emailaddress'], example: 'one@example.com' },
    { field: 'group', heading: 'Group', aliases: ['customergroup'], example: 'Retail' },
    { field: 'credit_limit', heading: 'Credit limit', example: '50,000.00' },
    { field: 'credit_days', heading: 'Credit days', example: '30' },
    { field: 'on_hold', heading: 'On hold', aliases: ['hold'], example: 'No' },
    { field: 'active', heading: 'Active', aliases: ['isactive'], example: 'Yes' },
  ],
  suppliers: [
    {
      field: 'code',
      heading: 'Code',
      required: true,
      aliases: ['suppliercode', 'supplierno', 'vendorcode'],
      example: 'S001',
    },
    {
      field: 'name',
      heading: 'Name',
      required: true,
      aliases: ['suppliername', 'supplier', 'vendorname', 'vendor'],
      example: 'Example Supplier (delete this row)',
    },
    { field: 'short_name', heading: 'Short name', example: 'EXAMPLE' },
    { field: 'address1', heading: 'Address 1', aliases: ['address'], example: '2 Example Road' },
    { field: 'address2', heading: 'Address 2', example: '' },
    { field: 'address3', heading: 'Address 3', example: '' },
    { field: 'city', heading: 'City', aliases: ['town'], example: 'Exampletown' },
    {
      field: 'mobile',
      heading: 'Mobile',
      aliases: ['mobileno', 'mobilenumber'],
      example: '077 555 0102',
    },
    {
      field: 'phone',
      heading: 'Phone',
      aliases: ['phoneno', 'phonenumber', 'telephone', 'tel'],
      example: '011 555 0102',
    },
    {
      field: 'terms_days',
      heading: 'Terms days',
      aliases: ['paymentterms', 'paymenttermsdays', 'creditdays'],
      example: '30',
    },
    { field: 'active', heading: 'Active', aliases: ['isactive'], example: 'Yes' },
  ],
};

/** Opening stock comes from a physical count, so these item headings are refused by name. */
const STOCK_HEADINGS: ReadonlySet<string> = new Set([
  'stock',
  'qty',
  'quantity',
  'onhand',
  'qtyonhand',
  'quantityonhand',
  'stockonhand',
  'currentstock',
  'openingstock',
  'openingqty',
  'openingquantity',
  'openingbalance',
  'stockqty',
  'stockquantity',
  'stockbalance',
  'stockvalue',
  'balance',
  'balanceqty',
]);

/** Opening balances are not imported, so these customer and supplier headings are refused by name. */
const BALANCE_HEADINGS: ReadonlySet<string> = new Set([
  'balance',
  'openingbalance',
  'currentbalance',
  'balancedue',
  'outstanding',
  'outstandingbalance',
  'amountdue',
  'due',
  'arrears',
  'receivable',
  'payable',
]);

/** A heading without case, spaces, punctuation and a money or percent unit in brackets. */
export function headingKey(heading: string): string {
  return heading
    .toLowerCase()
    .replace(/[([](rs\.?|lkr|%)[)\]]/g, '')
    .replace(/[^\p{L}\p{N}]/gu, '');
}

const FIELD_BY_HEADING: Readonly<Record<CsvKind, ReadonlyMap<string, string>>> = {
  items: headingMap('items'),
  customers: headingMap('customers'),
  suppliers: headingMap('suppliers'),
};

function headingMap(kind: CsvKind): Map<string, string> {
  const map = new Map<string, string>();
  for (const c of CSV_COLUMNS[kind]) {
    for (const key of [headingKey(c.heading), ...(c.aliases ?? [])]) map.set(key, c.field);
  }
  return map;
}

/** The field a heading names in a file of this kind, or why it names none. */
export function fieldOf(
  kind: CsvKind,
  heading: string,
): { field: string } | { refused: 'STOCK_COLUMN' | 'BALANCE_COLUMN' | 'UNKNOWN_COLUMN' } {
  const key = headingKey(heading);
  const field = FIELD_BY_HEADING[kind].get(key);
  if (field !== undefined) return { field };
  if (kind === 'items' && STOCK_HEADINGS.has(key)) return { refused: 'STOCK_COLUMN' };
  if (kind !== 'items' && BALANCE_HEADINGS.has(key)) return { refused: 'BALANCE_COLUMN' };
  return { refused: 'UNKNOWN_COLUMN' };
}

function knownCount(kind: CsvKind, headings: readonly string[]): number {
  return headings.filter((h) => {
    const f = fieldOf(kind, h);
    return 'field' in f || f.refused !== 'UNKNOWN_COLUMN';
  }).length;
}

/** How many headings some kind knows: picks the delimiter. */
export function headingScore(headings: readonly string[]): number {
  return Math.max(...CSV_KINDS.map((k) => knownCount(k, headings)));
}

/**
 * The kind of file the headings describe, or null when more than one kind fits (for example only
 * Code, Name and Mobile): then the user chooses.
 */
export function detectKind(headings: readonly string[]): CsvKind | null {
  const named = headings.filter((h) => h.trim() !== '');
  const complete = (kind: CsvKind): boolean => {
    const fields = new Set(
      named.map((h) => fieldOf(kind, h)).flatMap((f) => ('field' in f ? [f.field] : [])),
    );
    return CSV_COLUMNS[kind].every((c) => !c.required || fields.has(c.field));
  };
  const scored = CSV_KINDS.map((kind) => ({
    kind,
    complete: complete(kind),
    known: knownCount(kind, named),
  }));
  const candidates = scored.some((s) => s.complete) ? scored.filter((s) => s.complete) : scored;
  const top = Math.max(...candidates.map((s) => s.known));
  const winners = candidates.filter((s) => s.known === top);
  return top > 0 && winners.length === 1 ? (winners[0]?.kind ?? null) : null;
}

/** The headings a file of this kind must have. */
export function requiredHeadings(kind: CsvKind): string[] {
  return CSV_COLUMNS[kind].filter((c) => c.required).map((c) => c.heading);
}

/** The template file of one kind: the heading row and one invented example row. */
export function templateCsv(kind: CsvKind): { name: string; content: string } {
  const columns = CSV_COLUMNS[kind];
  return {
    name: `storeline-${kind}-template.csv`,
    content: writeCsv([columns.map((c) => c.heading), columns.map((c) => c.example)]),
  };
}
