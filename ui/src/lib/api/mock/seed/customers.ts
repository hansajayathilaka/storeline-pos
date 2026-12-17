import type { Customer, CustomerGroup, Supplier } from '../../types';

type Row = [
  name: string,
  city: string,
  group: CustomerGroup,
  mobile: string,
  limit: number,
  balance: number,
  overdue: number,
  hold?: boolean,
];

/** All names are fictional. Amounts are in rupees; converted to cents on build. */
const CUSTOMERS: Row[] = [
  ['Lakmal Auto Garage', 'Kurunegala', 'MECHANIC', '071 555 0111', 50000, 48000, 0],
  ['Ajith Kumara', 'Kurunegala', 'RETAIL', '077 555 0112', 0, 0, 0],
  ['Bandara Motor Works', 'Kuliyapitiya', 'MECHANIC', '071 555 0113', 100000, 36250, 0],
  ['Chaminda Perera', 'Wariyapola', 'RETAIL', '070 555 0114', 0, 0, 0],
  ['Dinesh Cycle Centre', 'Kurunegala', 'TRADE', '077 555 0115', 250000, 118400, 42500],
  ['Fazil Motors', 'Puttalam', 'TRADE', '072 555 0116', 200000, 87500, 0],
  ['Gamini Three-Wheel Service', 'Narammala', 'MECHANIC', '071 555 0117', 75000, 61800, 31200],
  ['Hasitha Weerasinghe', 'Kurunegala', 'RETAIL', '076 555 0118', 0, 0, 0],
  ['Imran Auto Care', 'Chilaw', 'MECHANIC', '077 555 0119', 60000, 12500, 0],
  ['Janaka Garage', 'Polgahawela', 'MECHANIC', '071 555 0120', 80000, 0, 0],
  ['Kumar Tyre House', 'Kurunegala', 'TRADE', '037 555 0121', 150000, 94000, 0],
  ['Lasantha Silva', 'Alawwa', 'RETAIL', '070 555 0122', 0, 0, 0],
  ['Mohamed Rizwan', 'Kurunegala', 'RETAIL', '077 555 0123', 0, 0, 0],
  ['Nadeeka Motor Garage', 'Mawathagama', 'MECHANIC', '071 555 0124', 60000, 22750, 0, true],
  ['Oshada Rathnayake', 'Kurunegala', 'RETAIL', '076 555 0125', 0, 0, 0],
  ['Pradeep Bike Mart', 'Kegalle', 'TRADE', '077 555 0126', 300000, 205600, 68000],
  ['Rajan Auto Parts', 'Dambulla', 'TRADE', '077 555 0127', 120000, 45000, 0],
  ['Saman Kumara', 'Maho', 'RETAIL', '071 555 0128', 0, 0, 0],
  ['Thilak Service Station', 'Kurunegala', 'MECHANIC', '037 555 0129', 70000, 18900, 0],
  ['Upul Jayawardena', 'Ibbagamuwa', 'OTHER', '070 555 0130', 0, 0, 0],
  ['Vimal Motor Repairs', 'Bingiriya', 'MECHANIC', '071 555 0131', 50000, 9600, 0],
  ['Wijesekara Transport', 'Kurunegala', 'OTHER', '037 555 0132', 100000, 52300, 0],
  ['Yasantha Perera', 'Kurunegala', 'RETAIL', '077 555 0133', 0, 0, 0],
  ['Zubair Hardware & Spares', 'Puttalam', 'TRADE', '072 555 0134', 180000, 73200, 0],
  ['Ariyaratne Auto', 'Kurunegala', 'MECHANIC', '071 555 0135', 60000, 14400, 0],
];

export function buildCustomers(): Customer[] {
  const seq = new Map<string, number>();
  return CUSTOMERS.map(([name, city, group, mobile, limit, balance, overdue, hold], i) => {
    const letter = name.charAt(0).toUpperCase();
    const n = (seq.get(letter) ?? 0) + 1;
    seq.set(letter, n);
    return {
      id: i + 1,
      code: `${letter}${String(n).padStart(4, '0')}`,
      name,
      address1: `${10 + ((i * 7) % 90)}, Main Street`,
      address2: city,
      address3: '',
      city,
      mobile,
      phone: '',
      group,
      credit_limit: limit * 100,
      credit_days: group === 'RETAIL' || group === 'OTHER' ? 0 : 30,
      on_hold: hold === true,
      balance: balance * 100,
      overdue: overdue * 100,
      is_active: true,
      row_version: 1,
      tax_status: 'UNREGISTERED',
      tax_no: '',
    };
  });
}

type SRow = [name: string, city: string, mobile: string, terms: number, balance: number];

const SUPPLIERS: SRow[] = [
  ['Ceylon Auto Distributors', 'Colombo', '011 555 0201', 45, 385000],
  ['Pettah Motor Traders', 'Colombo', '011 555 0202', 30, 124500],
  ['Kandy Spares Importers', 'Kandy', '081 555 0203', 60, 0],
  ['Rolon Lanka Agencies', 'Colombo', '011 555 0204', 45, 212800],
  ['Island Lubricants', 'Colombo', '011 555 0205', 30, 96400],
  ['NGK Lanka Distribution', 'Colombo', '011 555 0206', 30, 0],
  ['Kurunegala Parts Depot', 'Kurunegala', '037 555 0207', 30, 58200],
  ['Samarasinghe Tyre Traders', 'Kandy', '081 555 0208', 60, 174000],
  ['Metro Bearings Co', 'Colombo', '011 555 0209', 45, 0],
  ['Lanka Battery House', 'Colombo', '011 555 0210', 30, 82600],
  ['Hillside Auto Imports', 'Kandy', '081 555 0211', 60, 143000],
  ['Wayamba Motor Spares', 'Kurunegala', '037 555 0212', 30, 31500],
  ['Orient Electricals', 'Colombo', '011 555 0213', 45, 0],
  ['Sathosa Cable Works', 'Colombo', '011 555 0214', 30, 17800],
  ['Mahaweli Filter Centre', 'Kandy', '081 555 0215', 45, 64900],
];

export function buildSuppliers(): Supplier[] {
  return SUPPLIERS.map(([name, city, mobile, terms, balance], i) => ({
    id: i + 1,
    code: `S${String(i + 1).padStart(3, '0')}`,
    name,
    city,
    mobile,
    terms_days: terms,
    balance: balance * 100,
    is_active: true,
    tax_status: 'UNREGISTERED',
    tax_no: '',
  }));
}
