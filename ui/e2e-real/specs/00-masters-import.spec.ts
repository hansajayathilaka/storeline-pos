// F22 master data import from the UI, against the real backend: the owner checks a package, imports it,
// checks it again (nothing changes), and the imported items, customers and suppliers are searchable.
// The package is synthetic (codes prefixed E2EMI). This spec runs first: the database holds no posted
// documents yet, so the import is accepted. Refusal after a posted document is in 99-masters-import-refused.
import { type Page, expect, test } from '@playwright/test';
import { E2E_BASE_URL } from '../config';
import { DEMO_USERS, activeTab, expectProductionUi, openFromPalette, signIn } from '../support';

const PREFIX = 'E2EMI';

const PACKAGE = {
  format: 'storeline-seed',
  version: 1,
  generated_from: 'e2e synthetic package',
  company: {
    name: 'Test Motors',
    proprietor: '',
    address1: '',
    address2: '',
    address3: '',
    phone1: '',
    phone2: '',
    email: '',
    br_no: '',
    tax_reg_no: '',
    tagline: '',
    footer: '',
  },
  categories: [{ short_code: 'E2EBRK', name: 'E2E BRAKE PADS', default_margin_bp: 0 }],
  makes: ['E2EMAKE'],
  vehicle_brands: ['E2EBRAND'],
  vehicle_models: [
    { brand: 'E2EBRAND', name: 'E2EMODEL', short_code: 'E2EMODEL', vehicle_type: 'M' },
  ],
  countries: [],
  units: [{ code: 'PCS', name: 'Pieces', allows_decimal: false }],
  banks: [],
  suppliers: [
    {
      code: `${PREFIX}-S01`,
      name: 'E2E Imported Supplier',
      short_name: 'E2E SUP',
      city: '',
      mobile: '',
      terms_days: 30,
      is_active: true,
      address1: '2 Supplier Lane',
    },
  ],
  customers: [
    {
      code: `${PREFIX}-C01`,
      name: 'E2E Imported Customer',
      address1: '',
      address2: '',
      address3: '',
      city: '',
      mobile: '',
      phone: '',
      group: 'RETAIL',
      credit_limit: 0,
      credit_days: 0,
      on_hold: false,
      is_active: true,
      email: 'e2e@example.test',
    },
  ],
  mechanics: [],
  items: [
    {
      code: `${PREFIX}-BRK-01`,
      part_no: 'E2E-P1',
      description: 'E2E imported brake shoe',
      category: 'E2EBRK',
      make: 'E2EMAKE',
      unit: 'PCS',
      is_stock: true,
      bin_location: '',
      selling_price: 15000,
      min_price: null,
      last_cost: 9000,
      margin_bp: 1500,
      last_supplier_discount_bp: 0,
      reorder_level: 0,
      reorder_qty: 0,
      preferred_supplier: `${PREFIX}-S01`,
      barcodes: [],
      fitments: [{ brand: 'E2EBRAND', model: 'E2EMODEL' }],
      equivalents: [`${PREFIX}-BRK-02`],
      is_active: true,
    },
    {
      code: `${PREFIX}-BRK-02`,
      part_no: 'E2E-P2',
      description: 'E2E imported brake shoe, copy',
      category: 'E2EBRK',
      make: null,
      unit: 'PCS',
      is_stock: true,
      bin_location: '',
      selling_price: 14000,
      min_price: null,
      last_cost: 8000,
      margin_bp: 1500,
      last_supplier_discount_bp: 0,
      reorder_level: 0,
      reorder_qty: 0,
      preferred_supplier: null,
      barcodes: [],
      fitments: [{ universal: true }],
      equivalents: [],
      is_active: true,
    },
  ],
  demo_users: [],
};

async function chooseFile(page: Page): Promise<void> {
  await page.locator('#masters-file').setInputFiles({
    name: 'e2e-masters.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(PACKAGE), 'utf8'),
  });
  await expect(page.getByText('Chosen: e2e-masters.json')).toBeVisible();
}

test.describe('master data import (F22)', () => {
  test('owner checks and imports a package from the UI; a repeat changes nothing; the rows are searchable', async ({
    page,
    request,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'import master data');
    await expect(activeTab(page)).toHaveText(/Import master data/);
    await expect(
      page.getByText('Choose the spreadsheets of your items, customers and suppliers'),
    ).toBeVisible();
    await expectProductionUi(page);

    await chooseFile(page);
    await page.getByRole('button', { name: 'Check file' }).click();
    await expect(page.getByText('What the import will do')).toBeVisible();
    await expect(page.locator('tr[data-entity="items"] td').first()).toHaveText('2');
    await page.getByRole('button', { name: 'Import into this database' }).click();
    await expect(page.getByText(/imported from e2e-masters\.json/)).toBeVisible({
      timeout: 30_000,
    });
    await expect(page.getByText('What was imported')).toBeVisible();

    // The same file again: nothing is new or changed.
    await page.getByRole('button', { name: 'Check file' }).click();
    const cells = page.locator('tr[data-entity="items"] td');
    await expect(cells).toHaveText(['2', '0', '0', '2', '0']);

    // The backend finds the imported rows (same session rules as the screens).
    const login = await request.post(`${E2E_BASE_URL}/api/auth_login`, {
      data: { user_code: DEMO_USERS.owner.code, secret: DEMO_USERS.owner.pin },
    });
    const { token } = (await login.json()) as { token: string };
    const auth = { Authorization: `Bearer ${token}` };
    const items = await request.post(`${E2E_BASE_URL}/api/items_search`, {
      headers: auth,
      data: { query: PREFIX, limit: 20 },
    });
    const hits = ((await items.json()) as { hits: { code: string }[] }).hits.map((h) => h.code);
    expect(hits).toEqual(expect.arrayContaining([`${PREFIX}-BRK-01`, `${PREFIX}-BRK-02`]));
    const customers = await request.post(`${E2E_BASE_URL}/api/customers_search`, {
      headers: auth,
      data: { query: PREFIX, limit: 20 },
    });
    expect(
      ((await customers.json()) as { customers: { code: string }[] }).customers.map((c) => c.code),
    ).toContain(`${PREFIX}-C01`);
    const suppliers = await request.post(`${E2E_BASE_URL}/api/suppliers_search`, {
      headers: auth,
      data: { query: PREFIX, limit: 20 },
    });
    expect(
      ((await suppliers.json()) as { suppliers: { code: string }[] }).suppliers.map((s) => s.code),
    ).toContain(`${PREFIX}-S01`);
  });
});
