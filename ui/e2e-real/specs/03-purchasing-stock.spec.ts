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

// Seed item used for receiving: a stock item from the demo fixture, with no opening stock (D5).
const ITEM = 'GBLB H4 01';

test.describe('purchasing and stock', () => {
  test('GRN: draft, save, post; on hand and history update', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'new grn');
    await expect(page.getByRole('button', { name: 'Choose supplier F4' })).toBeVisible();

    // Supplier from the picker, by keyboard: F4, type the code, Enter.
    await page.keyboard.press('F4');
    await page.getByLabel('Search suppliers').fill('Ceylon');
    await expect(
      page.getByRole('dialog', { name: 'Supplier search' }).getByText('Ceylon Auto Distributors'),
    ).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('button', { name: /Ceylon Auto Distributors/ })).toBeVisible();

    const invoice = uniq('SI');
    await page.getByLabel('Supplier invoice no.').fill(invoice);
    await page.getByLabel('Item', { exact: true }).fill(ITEM);
    await page.keyboard.press('Enter');
    await page.getByLabel(`Quantity for ${ITEM}`).fill('5');
    await expectNoHorizontalOverflow(page);

    // Save as a draft: nothing is posted, stock does not move, and the tab closes.
    await page.keyboard.press('F6');
    await expect(page.getByText('GRN draft saved')).toBeVisible();

    // Reopen the draft from the GRN list by its supplier invoice number, then post it.
    await openFromPalette(page, 'goods received');
    await expect(page.getByRole('heading', { name: 'Goods received' })).toBeVisible();
    await page.getByLabel(/GRN or invoice no/i).fill(invoice);
    await page.getByRole('button', { name: /Search/ }).click();
    const draftRow = page.getByRole('row', { name: new RegExp(`${invoice}.*Draft`) });
    await expect(draftRow).toHaveCount(1);
    await draftRow.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText('DRAFT', { exact: true }).first()).toBeVisible();
    await page.keyboard.press('F5');
    const posted = page.getByText(/GRN-\d{6} POSTED/);
    await expect(posted).toBeVisible();
    const number = (await posted.innerText()).split(' ')[0] ?? '';
    expect(number).toMatch(/^GRN-\d{6}$/);
    // Posting opens the print preview of the GRN (dot-matrix). Escape closes it.
    const preview = page.getByRole('dialog', { name: 'Print preview' });
    await expect(preview).toBeVisible();
    await expect(preview).toContainText(number);
    await page.keyboard.press('Escape');
    await expect(preview).toHaveCount(0);

    // Inventory: on hand is 5 for the item we received.
    await openFromPalette(page, 'inventory');
    await expect(activeTab(page)).toHaveText(/Inventory/);
    await page.getByLabel('Search stock').fill(ITEM);
    const row = page.getByRole('row', { name: new RegExp(ITEM) });
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('5');

    // Stock history: a receipt movement for the item.
    await openFromPalette(page, 'history');
    await expect(activeTab(page)).toHaveText(/Stock history/);
    await page.getByLabel('Item', { exact: true }).fill(ITEM);
    await page.keyboard.press('Enter'); // picks the item
    await expect(page.getByText(`${ITEM} · `)).toBeVisible();
    await page.getByRole('button', { name: /Search/ }).click();
    await expect(page.getByRole('row', { name: new RegExp(number) }).first()).toBeVisible();
    await expectProductionUi(page);
  });
});
