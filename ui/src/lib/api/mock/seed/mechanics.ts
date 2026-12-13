import type { Mechanic } from '../../types';

/** Fictional mechanics/garages for the `Alt+M` picker (F15). Commission runs in a later slice. */
const ROWS: [code: string, name: string, garage: string, mobile: string, bp: number][] = [
  ['A-01', 'Sunil Fernando', 'Sunil Motors', '071 555 0311', 500],
  ['A-02', 'Ravi Chandran', 'Ravi Bike Works', '077 555 0312', 500],
  ['A-03', 'Mohamed Nazeer', 'Nazeer Auto', '072 555 0313', 400],
  ['A-04', 'Tissa Kumara', 'Tissa Garage', '071 555 0314', 500],
  ['A-05', 'Anura Silva', 'Silva Three-Wheel Service', '070 555 0315', 600],
  ['A-06', 'Kamal Perera', 'Kamal Motor House', '076 555 0316', 0],
  ['A-07', 'Wasantha Bandara', 'Bandara Repairs', '071 555 0317', 500],
  ['A-08', 'Priyantha Jayalath', 'Jayalath Motors', '077 555 0318', 0],
];

export function buildMechanics(): Mechanic[] {
  return ROWS.map(([code, name, garage_name, mobile, commission_bp], i) => ({
    id: i + 1,
    code,
    name,
    garage_name,
    mobile,
    commission_bp,
    is_active: true,
  }));
}
