// F22 master data import is refused once the database holds a posted document. This spec posts a GRN
// itself, so it does not depend on the order of the other specs; it runs last by its file name.
import { expect, test } from '@playwright/test';
import { DEMO_USERS, activeTab, openFromPalette, postGrn, signIn } from '../support';

test.describe('master data import refused (F22)', () => {
  test('after a posted document the screen says why and offers no import', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, 'GBLB IND10 01', 1);

    await openFromPalette(page, 'import master data');
    await expect(activeTab(page)).toHaveText(/Import master data/);
    await page.locator('#masters-file').setInputFiles({
      name: 'refused.json',
      mimeType: 'application/json',
      buffer: Buffer.from(
        JSON.stringify({
          format: 'storeline-seed',
          version: 1,
          generated_from: 'refused',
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
          categories: [],
          makes: [],
          vehicle_brands: [],
          vehicle_models: [],
          countries: [],
          units: [],
          banks: [],
          suppliers: [],
          customers: [],
          mechanics: [],
          items: [],
          demo_users: [],
        }),
        'utf8',
      ),
    });
    await page.getByRole('button', { name: 'Check file' }).click();
    await expect(page.getByText(/already holds posted documents/)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Import into this database' })).toBeDisabled();
  });
});
