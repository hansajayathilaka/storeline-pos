import type { RefData } from '../../types';

export const VEHICLE_MODELS: RefData['vehicle_models'] = [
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

export const CATEGORIES: RefData['categories'] = [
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

export function buildRefData(): RefData {
  return {
    makes: [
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
    ],
    categories: CATEGORIES,
    vehicle_models: VEHICLE_MODELS,
    banks: BANKS,
    units: UNITS,
  };
}
