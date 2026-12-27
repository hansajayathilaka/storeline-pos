import type { RefData, RefListEntry, RefListKind } from '../../types';

export const VEHICLE_MODELS: {
  brand: string;
  model: string;
  kind: 'MOTORCYCLE' | 'THREE_WHEELER';
}[] = [
  { brand: 'Bajaj', model: 'CT100', kind: 'MOTORCYCLE' },
  { brand: 'Bajaj', model: 'Discover 125', kind: 'MOTORCYCLE' },
  { brand: 'Bajaj', model: 'Pulsar 150', kind: 'MOTORCYCLE' },
  { brand: 'Bajaj', model: 'Platina', kind: 'MOTORCYCLE' },
  { brand: 'Bajaj', model: 'Boxer', kind: 'MOTORCYCLE' },
  { brand: 'TVS', model: 'Apache', kind: 'MOTORCYCLE' },
  { brand: 'Honda', model: 'Dio', kind: 'MOTORCYCLE' },
  { brand: 'Honda', model: 'CD 125', kind: 'MOTORCYCLE' },
  { brand: 'Yamaha', model: 'FZ', kind: 'MOTORCYCLE' },
  { brand: 'Yamaha', model: 'Ray ZR', kind: 'MOTORCYCLE' },
  { brand: 'Bajaj', model: 'RE', kind: 'THREE_WHEELER' },
  { brand: 'Bajaj', model: 'RE 4S', kind: 'THREE_WHEELER' },
  { brand: 'TVS', model: 'King', kind: 'THREE_WHEELER' },
];

export const CATEGORIES: { code: string; name: string }[] = [
  { code: 'BRK', name: 'Brakes' },
  { code: 'CLU', name: 'Clutch' },
  { code: 'CHN', name: 'Chain & sprocket' },
  { code: 'SPK', name: 'Spark plugs' },
  { code: 'CAB', name: 'Cables' },
  { code: 'BLB', name: 'Bulbs & lamps' },
  { code: 'FLT', name: 'Filters' },
  { code: 'PST', name: 'Piston & engine' },
  { code: 'BRG', name: 'Bearings' },
  { code: 'MIR', name: 'Mirrors' },
  { code: 'OIL', name: 'Lubricants' },
  { code: 'ELE', name: 'Electrical' },
  { code: 'TYR', name: 'Tyres & tubes' },
  { code: 'LEV', name: 'Levers & grips' },
  { code: 'SUS', name: 'Suspension' },
  { code: 'LAB', name: 'Labour' },
  { code: 'SND', name: 'Sundry' },
];

export const BANKS = [
  'Bank of Ceylon',
  "People's Bank",
  'Commercial Bank',
  'Hatton National Bank',
  'Sampath Bank',
  'Seylan Bank',
  'Nations Trust Bank',
  'DFCC Bank',
];

export const UNITS: RefData['units'] = [
  { code: 'Nos', name: 'Numbers', allows_decimals: false },
  { code: 'Set', name: 'Set', allows_decimals: false },
  { code: 'Pair', name: 'Pair', allows_decimals: false },
  { code: 'L', name: 'Litre', allows_decimals: true },
  { code: 'm', name: 'Metre', allows_decimals: true },
  { code: 'Hr', name: 'Hour', allows_decimals: true },
];

export const COUNTRIES = ['China', 'India', 'Japan', 'Sri Lanka', 'Thailand'];

export const MAKES = [
  'Bajaj Genuine',
  'TVS Genuine',
  'Honda Genuine',
  'Yamaha Genuine',
  'NGK',
  'Castrol',
  'Valvoline',
  'Motul',
  'Ceat',
  'MRF',
  'DSI',
  'Exide',
  'Philips',
  'Minda',
  'Rolon',
  'Local',
];

const BRANDS = [...new Set(VEHICLE_MODELS.map((v) => v.brand))];

/** The lists with maintenance screens (F03-FR-008), with ids, as the mock keeps them. */
export function buildRefEntries(): RefListEntry[] {
  const entries: RefListEntry[] = [];
  const add = (kind: RefListKind, name: string, over: Partial<RefListEntry> = {}) => {
    const id = entries.filter((e) => e.kind === kind).length + 1;
    entries.push({
      kind,
      id: kind === 'UNIT' ? 0 : id,
      code: null,
      allows_decimal: null,
      name,
      is_active: true,
      parent_id: null,
      default_margin_bp: null,
      short_code: null,
      brand_id: null,
      brand_name: null,
      vehicle_type: null,
      row_version: 1,
      ...over,
    });
  };
  for (const name of MAKES) add('MAKE', name);
  for (const c of CATEGORIES) add('CATEGORY', c.name, { short_code: c.code });
  for (const name of BRANDS) add('VEHICLE_BRAND', name);
  for (const v of VEHICLE_MODELS) {
    add('VEHICLE_MODEL', v.model, {
      brand_id: BRANDS.indexOf(v.brand) + 1,
      brand_name: v.brand,
      vehicle_type: v.kind === 'THREE_WHEELER' ? 'T' : 'M',
    });
  }
  for (const name of COUNTRIES) add('COUNTRY', name);
  for (const u of UNITS)
    add('UNIT', u.name, { code: u.code, allows_decimal: u.allows_decimals });
  BANKS.forEach((name, i) => add('BANK', name, { code: `BANK${i + 1}` }));
  return entries;
}
