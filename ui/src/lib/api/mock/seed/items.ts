import type { Fitment, Item, StockMovement } from '../../types';
import { createPrng, randInt } from '../prng';
import { marginBpOf, priceFromMargin } from '../rules/rounding';

/** Vehicle keys used by the generator: [type letter, short code, brand, model, genuine make]. */
export const V = {
  CT100: ['M', 'CT100', 'Bajaj', 'CT100', 'Bajaj Genuine'],
  DI125: ['M', 'DI125', 'Bajaj', 'Discover 125', 'Bajaj Genuine'],
  PU150: ['M', 'PU150', 'Bajaj', 'Pulsar 150', 'Bajaj Genuine'],
  PLT: ['M', 'PLT', 'Bajaj', 'Platina', 'Bajaj Genuine'],
  BOXR: ['M', 'BOXR', 'Bajaj', 'Boxer', 'Bajaj Genuine'],
  APCH: ['M', 'APCH', 'TVS', 'Apache', 'TVS Genuine'],
  DIO: ['M', 'DIO', 'Honda', 'Dio', 'Honda Genuine'],
  CD125: ['M', 'CD125', 'Honda', 'CD 125', 'Honda Genuine'],
  FZ: ['M', 'FZ', 'Yamaha', 'FZ', 'Yamaha Genuine'],
  RAYZR: ['M', 'RAYZR', 'Yamaha', 'Ray ZR', 'Yamaha Genuine'],
  RE205: ['T', 'RE205', 'Bajaj', 'RE', 'Bajaj Genuine'],
  RE4S: ['T', 'RE4S', 'Bajaj', 'RE 4S', 'Bajaj Genuine'],
  KING: ['T', 'KING', 'TVS', 'King', 'TVS Genuine'],
} as const;
type VKey = keyof typeof V;

interface Spec {
  cat: string;
  /** Model short code for the item code; generic parts use their own (e.g. '6201'). */
  model: string;
  type: 'M' | 'T' | 'G';
  description: string;
  make: string;
  unit: string;
  decimals?: boolean;
  costRs: number;
  fits: Fitment[];
  isStock?: boolean;
  /** Sale price override in rupees (named fixtures). */
  priceRs?: number;
  genuine?: boolean;
}

export const MARGIN_BP: Record<string, number> = {
  BRK: 3800,
  CLU: 3500,
  CHN: 3200,
  SPK: 4000,
  CAB: 5500,
  BLB: 5000,
  FLT: 4500,
  PST: 3000,
  BRG: 4500,
  MIR: 4000,
  OIL: 1800,
  ELE: 3500,
  TYR: 2200,
  LEV: 5000,
  SUS: 3300,
  LAB: 0,
  SND: 0,
};

const UNIVERSAL: Fitment[] = [
  { brand_id: null, model_id: null, brand: '', model: null, is_universal: true },
];
const fit = (...keys: VKey[]): Fitment[] =>
  keys.map((k) => ({
    brand_id: null, // ids are filled in by the seed (db.ts)
    model_id: null,
    brand: V[k][2],
    model: V[k][3],
    is_universal: false,
  }));

const specs: Spec[] = [];

/** One spec per vehicle: `desc` is the part name, rows are [vehicle, costRs]. */
function fam(
  cat: string,
  desc: string,
  rows: [VKey, number][],
  o: { make?: string; unit?: string } = {},
): void {
  for (const [k, costRs] of rows) {
    const v = V[k];
    specs.push({
      cat,
      model: v[1],
      type: v[0],
      description: `${desc} - ${v[3]}`,
      make: o.make ?? v[4],
      unit: o.unit ?? 'Nos',
      costRs,
      fits: fit(k),
      genuine: o.make === undefined,
    });
  }
}

function one(
  cat: string,
  model: string,
  type: Spec['type'],
  description: string,
  make: string,
  costRs: number,
  o: Partial<Spec> = {},
): void {
  specs.push({
    cat,
    model,
    type,
    description,
    make,
    unit: o.unit ?? 'Nos',
    costRs,
    fits: o.fits ?? UNIVERSAL,
    ...o,
  });
}

// Brakes
fam(
  'BRK',
  'Brake shoe set rear',
  [
    ['CT100', 650],
    ['DI125', 720],
    ['PU150', 780],
    ['PLT', 640],
    ['BOXR', 690],
    ['CD125', 600],
    ['RE205', 1050],
  ],
  { unit: 'Set' },
);
fam(
  'BRK',
  'Disc pad front',
  [
    ['PU150', 1200],
    ['FZ', 1650],
    ['APCH', 1550],
  ],
  { unit: 'Set' },
);
one('BRK', 'CT100', 'M', 'Brake shoe set rear - CT100 (Rolon)', 'Rolon', 520, {
  unit: 'Set',
  fits: fit('CT100'),
});
// Clutch
fam(
  'CLU',
  'Clutch plate set',
  [
    ['CT100', 1350],
    ['DI125', 1450],
    ['PU150', 1750],
    ['PLT', 1300],
    ['RE205', 2650],
  ],
  { unit: 'Set' },
);
fam('CLU', 'Clutch cable', [
  ['CT100', 220],
  ['PU150', 260],
  ['PLT', 230],
  ['BOXR', 240],
  ['CD125', 215],
]);
// Chain & sprocket
fam(
  'CHN',
  'Chain sprocket kit',
  [
    ['CT100', 2450],
    ['DI125', 2650],
    ['PU150', 3150],
    ['PLT', 2500],
    ['BOXR', 2600],
    ['APCH', 3300],
    ['CD125', 2700],
    ['FZ', 3500],
  ],
  { unit: 'Set' },
);
one('CHN', 'CT100', 'M', 'Chain sprocket kit - CT100 (Rolon)', 'Rolon', 1950, {
  unit: 'Set',
  fits: fit('CT100'),
});
// Spark plugs (NGK)
for (const [k, code, c] of [
  ['CT100', 'D8EA', 380],
  ['DI125', 'CR7HSA', 450],
  ['PU150', 'CR8EIX', 1150],
  ['PLT', 'C7HSA', 390],
  ['APCH', 'CR8E', 520],
  ['FZ', 'CR7HIX', 1050],
  ['DIO', 'CR7HSA', 430],
  ['RE205', 'B6HS', 360],
] as [VKey, string, number][]) {
  one('SPK', V[k][1], V[k][0], `Spark plug NGK ${code} - ${V[k][3]}`, 'NGK', c, { fits: fit(k) });
}
// Cables
fam('CAB', 'Throttle cable', [
  ['CT100', 210],
  ['DI125', 230],
  ['PU150', 250],
  ['PLT', 215],
]);
fam('CAB', 'Speedometer cable', [
  ['CT100', 260],
  ['PU150', 290],
]);
// Bulbs
one('BLB', 'H4', 'G', 'Headlamp bulb 12V 35/35W', 'Philips', 170);
one('BLB', 'LEDH4', 'G', 'LED headlamp bulb H4 12V', 'Philips', 2450);
one('BLB', 'IND10', 'G', 'Indicator bulb 12V 10W', 'Philips', 120);
one('BLB', 'TL521', 'G', 'Tail lamp bulb 12V 5/21W', 'Philips', 130);
one('BLB', 'RE6055', 'T', 'Headlamp bulb halogen 12V 60/55W - three-wheeler', 'Philips', 380, {
  fits: [{ brand_id: null, model_id: null, brand: 'Bajaj', model: null, is_universal: false }],
});
// Filters
fam('FLT', 'Air filter', [
  ['CT100', 480],
  ['DI125', 520],
  ['PU150', 650],
  ['PLT', 490],
  ['APCH', 620],
  ['FZ', 780],
  ['DIO', 540],
]);
fam('FLT', 'Oil filter', [
  ['PU150', 280],
  ['FZ', 360],
  ['APCH', 330],
]);
// Piston and engine
fam(
  'PST',
  'Piston kit STD',
  [
    ['CT100', 2850],
    ['DI125', 3100],
    ['PU150', 3600],
    ['PLT', 2900],
    ['BOXR', 3000],
    ['APCH', 3800],
  ],
  { unit: 'Set' },
);
fam(
  'PST',
  'Head gasket set',
  [
    ['CT100', 450],
    ['DI125', 520],
    ['PU150', 680],
    ['PLT', 460],
  ],
  { unit: 'Set' },
);
// Bearings (universal)
for (const [n, c] of [
  ['6201', 190],
  ['6202', 210],
  ['6203', 240],
  ['6301', 330],
  ['6004', 380],
  ['6205', 430],
] as [string, number][]) {
  one('BRG', n, 'G', `Ball bearing ${n}-2RS`, 'Local', c);
}
// Mirrors
fam(
  'MIR',
  'Rear view mirror pair',
  [
    ['CT100', 780],
    ['PU150', 950],
    ['DIO', 820],
  ],
  { make: 'Minda', unit: 'Pair' },
);
one('MIR', 'RE205', 'T', 'Side mirror - three-wheeler', 'Local', 620, {
  fits: fit('RE205', 'RE4S'),
});
// Lubricants
one('OIL', '4T2050', 'M', 'Engine oil 4T 20W-50 1 L - Castrol GTX', 'Castrol', 1180);
one('OIL', '4T2050', 'M', 'Engine oil 4T 20W-50 1 L - Valvoline', 'Valvoline', 1090);
one('OIL', '4T2050', 'M', 'Engine oil 4T 20W-50 1 L - Motul 3000', 'Motul', 1650);
one('OIL', '4T1030', 'M', 'Engine oil 4T 10W-30 1 L - Castrol Activ', 'Castrol', 1250);
one('OIL', '2T', 'M', 'Two-stroke oil 500 ml', 'Castrol', 380);
one('OIL', 'GEAR80', 'G', 'Gear oil 80W-90 1 L', 'Castrol', 690);
one('OIL', 'GEARLS', 'G', 'Gear oil 80W-90 loose (per litre)', 'Castrol', 620, {
  unit: 'L',
  decimals: true,
});
one('OIL', 'DOT3', 'G', 'Brake fluid DOT 3 350 ml', 'Castrol', 420);
one('OIL', 'CHLUBE', 'G', 'Chain lube spray 250 ml', 'Motul', 780);
one('OIL', 'GRS500', 'G', 'Multi-purpose grease 500 g', 'Valvoline', 520);
// Electrical
fam('ELE', 'CDI unit', [
  ['CT100', 1650],
  ['DI125', 1950],
  ['PU150', 2450],
]);
fam('ELE', 'Ignition coil', [
  ['CT100', 900],
  ['PU150', 1350],
]);
fam('ELE', 'Regulator rectifier', [
  ['CT100', 980],
  ['PU150', 1450],
  ['RE205', 1750],
]);
one('ELE', '12V5AH', 'M', 'Battery 12V 5Ah maintenance free', 'Exide', 5400);
one('ELE', '12V9AH', 'T', 'Battery 12V 9Ah - three-wheeler', 'Exide', 9800, {
  fits: fit('RE205', 'RE4S'),
});
one('ELE', 'HORN12', 'G', 'Horn 12V electric', 'Minda', 280);
one('ELE', 'FLSH12', 'G', 'Flasher relay 12V', 'Minda', 190);
// Tyres and tubes
one('TYR', 'T27517', 'M', 'Tube 2.75-17', 'Ceat', 650);
one('TYR', 'T27517', 'M', 'Tube 2.75-17', 'MRF', 690);
one('TYR', 'T30017', 'M', 'Tube 3.00-17', 'Ceat', 750);
one('TYR', 'R27517', 'M', 'Tyre 2.75-17 4PR', 'Ceat', 3850);
one('TYR', 'R30018', 'M', 'Tyre 3.00-18 6PR', 'DSI', 4400);
one('TYR', 'R4008', 'T', 'Tyre 4.00-8 6PR - three-wheeler', 'DSI', 4900, {
  fits: fit('RE205', 'RE4S', 'KING'),
});
// Levers and grips
fam('LEV', 'Brake lever', [
  ['CT100', 240],
  ['PU150', 330],
]);
fam('LEV', 'Clutch lever', [
  ['CT100', 230],
  ['PU150', 320],
]);
one('LEV', 'GRIP', 'G', 'Handle grip pair', 'Local', 280, { unit: 'Pair' });
// Suspension and three-wheeler specifics
fam(
  'SUS',
  'Front fork oil seal pair',
  [
    ['PU150', 480],
    ['CT100', 420],
  ],
  { unit: 'Pair' },
);
fam(
  'SUS',
  'Rear shock absorber pair',
  [
    ['CT100', 4200],
    ['PLT', 4300],
  ],
  { unit: 'Pair' },
);
// Labour and sundry (non-stock)
one('LAB', 'SERV', 'G', 'Labour - general service', 'Workshop', 0, {
  unit: 'Hr',
  decimals: true,
  isStock: false,
  priceRs: 500,
});
one('LAB', 'TUNE', 'G', 'Labour - engine tuning', 'Workshop', 0, {
  unit: 'Nos',
  isStock: false,
  priceRs: 1200,
});
one('LAB', 'TYRFIT', 'G', 'Labour - tyre fitting', 'Workshop', 0, {
  unit: 'Nos',
  isStock: false,
  priceRs: 250,
});
one('SND', 'SUNDRY', 'G', 'Sundry item (enter price)', 'Local', 0, { isStock: false, priceRs: 0 });

/** Two items that look like duplicates; the search tests use them. */
const EQUIVALENT_CODES: [string, string][] = [
  ['MOIL 4T2050 01', 'MOIL 4T2050 02'],
  ['MOIL 4T2050 01', 'MOIL 4T2050 03'],
  ['MTYR T27517 01', 'MTYR T27517 02'],
  ['MBRK CT100 01', 'MBRK CT100 02'],
  ['MCHN CT100 01', 'MCHN CT100 02'],
  ['MOIL 4T2050 02', 'MOIL 4T2050 03'],
];

const BARCODE_CODES = [
  'MOIL 4T2050 01',
  'MOIL 4T2050 02',
  'MOIL 4T1030 01',
  'MSPK CT100 01',
  'GBLB H4 01',
  'MTYR T27517 01',
  'MOIL 2T 01',
  'GOIL DOT3 01',
];

function ean13(body12: string): string {
  let sum = 0;
  for (let i = 0; i < 12; i++) sum += Number(body12[i]) * (i % 2 === 0 ? 1 : 3);
  return body12 + String((10 - (sum % 10)) % 10);
}

function vehiclesText(fits: Fitment[]): string {
  if (fits.some((f) => f.is_universal)) return 'Universal';
  return fits
    .map((f) => (f.model === null ? `${f.brand} (all models)` : `${f.brand} ${f.model}`))
    .join(', ');
}

export interface SeedItems {
  items: Item[];
  movements: StockMovement[];
}

export function buildItems(supplierCount: number, openingDate: string): SeedItems {
  const rng = createPrng(20260101);
  const seq = new Map<string, number>();
  const items: Item[] = [];
  const movements: StockMovement[] = [];
  const aisle: Record<string, string> = {
    BRK: 'A',
    CLU: 'A',
    CHN: 'B',
    SPK: 'C',
    CAB: 'C',
    BLB: 'C',
    FLT: 'D',
    PST: 'E',
    BRG: 'F',
    MIR: 'G',
    OIL: 'H',
    ELE: 'I',
    TYR: 'J',
    LEV: 'G',
    SUS: 'K',
    LAB: 'Z',
    SND: 'Z',
  };

  specs.forEach((s, idx) => {
    const id = idx + 1;
    const typeCat = `${s.type}${s.cat}`;
    const key = `${typeCat} ${s.model}`;
    const n = (seq.get(key) ?? 0) + 1;
    seq.set(key, n);
    const code = `${typeCat} ${s.model} ${String(n).padStart(2, '0')}`;

    const isStock = s.isStock ?? true;
    const cost = s.costRs * 100;
    const marginBp = MARGIN_BP[s.cat] ?? 0;
    const price = s.priceRs !== undefined ? s.priceRs * 100 : priceFromMargin(cost, marginBp);
    const shelf = `${aisle[s.cat] ?? 'Z'}-${String(randInt(rng, 1, 12)).padStart(2, '0')}-${randInt(rng, 1, 4)}`;

    items.push({
      id,
      code,
      part_no: s.genuine ? `${s.make.slice(0, 2).toUpperCase()}${randInt(rng, 10000, 99999)}` : '',
      description: s.description,
      make_id: null,
      make: s.make,
      category_id: null,
      category: s.cat,
      unit: s.unit,
      unit_allows_decimals: s.decimals ?? false,
      is_stock: isStock,
      bin_location: isStock ? shelf : '',
      selling_price: price,
      min_price: null,
      last_cost: cost,
      margin_bp: cost > 0 ? marginBpOf(cost, price) : 0,
      last_supplier_discount_bp: [0, 500, 1000, 1000, 1500][randInt(rng, 0, 4)] ?? 0,
      reorder_level: isStock ? randInt(rng, 2, 8) * 1000 : 0,
      reorder_qty: isStock ? randInt(rng, 4, 12) * 1000 : 0,
      preferred_supplier_id: isStock ? randInt(rng, 1, supplierCount) : null,
      tax_code_id: null,
      barcodes: [],
      fitments: s.fits,
      equivalent_ids: [],
      is_active: true,
      row_version: 1,
    });
  });

  const byCode = new Map(items.map((i) => [i.code, i]));
  const must = (code: string): Item => {
    const it = byCode.get(code);
    if (!it) throw new Error(`seed: unknown item code ${code}`);
    return it;
  };

  for (const [a, b] of EQUIVALENT_CODES) {
    const ia = must(a);
    const ib = must(b);
    if (!ia.equivalent_ids.includes(ib.id)) ia.equivalent_ids.push(ib.id);
    if (!ib.equivalent_ids.includes(ia.id)) ib.equivalent_ids.push(ia.id);
  }
  BARCODE_CODES.forEach((c, i) => {
    const it = must(c);
    it.barcodes.push(ean13(`479${String(100000000 + i * 7919 + it.id * 13).slice(0, 9)}`));
  });

  // Named fixtures (plan §6): negative-stock item, price-floor item, deactivated items.
  must('MOIL 4T2050 01').reorder_level = 6000;
  const floor = must('MBRK PU150 02');
  floor.last_cost = 120000;
  floor.selling_price = 145000;
  floor.margin_bp = marginBpOf(120000, 145000);
  const gone = must('MCLU BOXR 01');
  gone.is_active = false;
  const goneStock = must('MCAB DI125 01');
  goneStock.is_active = false;

  // Opening stock: Σ movements = on-hand. A handful are zero or below the reorder level.
  const fixedOnHand: Record<string, number> = {
    'MOIL 4T2050 01': 2000,
    'MCAB DI125 01': 4000,
    'MCLU BOXR 01': 0,
  };
  const lowBy = new Set(items.filter((_, i) => i % 11 === 3).map((i) => i.code));
  const zeroBy = new Set(items.filter((_, i) => i % 29 === 7).map((i) => i.code));
  let moveId = 1;
  for (const it of items) {
    if (!it.is_stock) continue;
    let qty: number;
    if (it.code in fixedOnHand) qty = fixedOnHand[it.code] ?? 0;
    else if (zeroBy.has(it.code)) qty = 0;
    else if (lowBy.has(it.code)) qty = Math.max(1, Math.floor(it.reorder_level / 1000) - 1) * 1000;
    else qty = randInt(rng, 6, 40) * 1000;
    if (it.unit_allows_decimals) qty += 500; // e.g. 24.5 litres
    if (qty === 0) continue;
    movements.push({
      id: moveId++,
      item_id: it.id,
      business_date: openingDate,
      type: 'OPENING',
      qty,
      unit_cost: it.last_cost,
      source_type: 'COUNT',
      source_no: 'OPENING',
      party_name: '',
      user_code: 'OWNER',
    });
  }
  return { items, movements };
}

export function vehiclesOf(item: Item): string {
  return vehiclesText(item.fitments);
}
