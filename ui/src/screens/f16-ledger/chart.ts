/** The sub-types a person may choose for each account type (sl-domain `AccountType::sub_types`). */
export const SUB_TYPES = {
  ASSET: [
    'CURRENT_ASSET',
    'FIXED_ASSET',
    'CONTRA_ASSET',
    'CASH',
    'BANK',
    'RECEIVABLE',
    'INVENTORY',
  ],
  LIABILITY: ['OTHER_LIABILITY', 'CUSTOMER_ADVANCE', 'PAYABLE', 'TAX', 'COMMISSION'],
  EQUITY: ['CAPITAL', 'DRAWINGS', 'RETAINED', 'OPENING'],
  INCOME: ['REVENUE', 'OTHER_INCOME'],
  EXPENSE: ['OPERATING_EXPENSE', 'COST_OF_SALES'],
} as const;

export type AccountType = keyof typeof SUB_TYPES;
export const ACCOUNT_TYPES = Object.keys(SUB_TYPES) as AccountType[];
