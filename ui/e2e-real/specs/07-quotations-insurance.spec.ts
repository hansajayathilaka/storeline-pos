import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
  signIn,
  uniq,
} from '../support';

const ITEM = 'GBLB LEDH4 01';

test.describe('quotations and insurance bills', () => {
  test('quotation: save, then convert to an invoice draft that opens in its own tab', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'quotations');
    await expect(activeTab(page)).toHaveText(/Quotations/);
    await page.getByRole('button', { name: /New quotation/ }).click();
    await expect(page.getByLabel('Item', { exact: true })).toBeVisible();
    await page.getByLabel('Item', { exact: true }).fill(ITEM);
    await page.keyboard.press('Enter');
    await page.getByLabel(`Quantity for ${ITEM}`).fill('2');
    await expectNoHorizontalOverflow(page);
    await page.keyboard.press('F5'); // Save quotation
    await expect(page.getByText('Quotation saved.')).toBeVisible();

    // Convert from the quotation: the invoice draft opens with the same line.
    await page.getByRole('button', { name: 'Convert to invoice' }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText('Invoice draft opened from the quotation.')).toBeVisible();
    await expect(page.getByLabel(`Quantity for ${ITEM}`)).toHaveValue('2');
    await expectProductionUi(page);
  });

  test('insurance bill: save a draft, issue it (numbered), then find it by claim number', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'insurance');
    await expect(activeTab(page)).toHaveText(/Insurance/);
    await page.getByRole('button', { name: /New bill/ }).click();

    const claim = uniq('CLM');
    await page.getByLabel('Claimant name').fill(`E2E Claimant ${claim}`);
    await page.getByLabel('Insurer').fill('Ceylinco Insurance');
    await page.getByLabel('Claim no.').fill(claim);
    // Lines come from the item search (F3) on a bill.
    await page.keyboard.press('F3');
    await page.getByLabel('Search items').fill(ITEM);
    await expect(page.getByRole('dialog', { name: 'Item search' }).getByText(ITEM)).toBeVisible();
    await page.keyboard.press('Enter');
    await page.getByLabel(`Quantity for ${ITEM}`).fill('1');
    await page.keyboard.press('F4'); // Save
    await expect(page.getByText('Bill saved.')).toBeVisible();

    await page.keyboard.press('F6'); // Issue
    await page.getByRole('dialog', { name: /Issue/ }).waitFor();
    await page.keyboard.press('y');
    await expect(page.getByText(/Bill .* issued\./)).toBeVisible();

    // Back to the list (the bill stays open in its own tab), then search by claim number.
    await page.getByRole('button', { name: /Back to list/ }).click();
    await page.getByLabel('Number, claim no. or claimant').fill(claim);
    await page.getByLabel('Number, claim no. or claimant').press('Enter');
    const row = page.getByRole('row', { name: new RegExp(claim) });
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('Issued');
  });
});
