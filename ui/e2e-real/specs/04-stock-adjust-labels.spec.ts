import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectProductionUi,
  openFromPalette,
  postGrn,
  signIn,
  uniq,
} from '../support';

// Items with no stock at the start of the run (opening stock comes from a count, D5).
const ITEM = 'GBLB TL521 01';

test.describe('stock adjustments and labels', () => {
  test('adjustment: a found line of +3 saved as a draft, then posted; on hand rises by 3', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'adjustments');
    await expect(activeTab(page)).toHaveText(/Stock adjustment/);
    await expect(page.getByRole('button', { name: 'Add item F3' })).toBeVisible();

    await page.getByRole('combobox', { name: /^Reason/ }).selectOption('FOUND');
    await page.getByLabel('Date', { exact: true }).fill('2026-12-17');
    await page.getByLabel('Note', { exact: true }).fill(uniq('found-'));

    // Add the item from the item search (F3), type its code, Enter picks the first match.
    await page.keyboard.press('F3');
    await page.getByLabel('Search items').fill(ITEM);
    await expect(page.getByRole('dialog', { name: 'Item search' }).getByText(ITEM)).toBeVisible();
    await page.keyboard.press('Enter');
    await page.getByLabel(`Quantity (+ in, − out)`).fill('3');

    await page.keyboard.press('F4'); // Save draft
    await expect(page.getByText('Adjustment saved.')).toBeVisible();

    // Reopen the draft: F8 posts; the confirmation takes Y.
    await page.keyboard.press('F8');
    await page.getByRole('dialog', { name: 'Post this adjustment?' }).waitFor();
    await page.keyboard.press('y');
    await expect(page.getByText('Adjustment posted.')).toBeVisible();

    await openFromPalette(page, 'inventory');
    await expect(activeTab(page)).toHaveText(/Inventory/);
    await page.getByLabel('Search stock').fill(ITEM);
    await expect(page.getByRole('row', { name: new RegExp(ITEM) })).toContainText('3');
    await expectProductionUi(page);
  });

  test('stock count: scope to one make, count one line, post; on hand takes the count', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'stock counts');
    await expect(activeTab(page)).toHaveText(/Stock count/);
    await expect(page.getByRole('button', { name: 'Start count' })).toBeVisible();

    // PHILIPS has five seed items: a small, predictable sheet.
    await page.getByRole('combobox', { name: /^Make/ }).selectOption('PHILIPS');
    await page.getByRole('button', { name: 'Start count' }).click();
    await expect(page.getByRole('button', { name: 'Post count' })).toBeVisible();

    const row = page.getByRole('row', { name: /GBLB LEDH4 01/ });
    await expect(row).toHaveCount(1);
    await row.getByRole('textbox', { name: 'Counted' }).fill('2');
    await page.keyboard.press('F4'); // Save counts
    await expect(page.getByText(/saved/i).first()).toBeVisible();

    await page.keyboard.press('F8'); // Post count
    // Items not counted keep their quantity by default (the other choice sets them to zero).
    const confirm = page.getByRole('dialog', { name: 'Post count' });
    await expect(confirm.getByRole('radio', { name: 'Keep their quantity' })).toBeChecked();
    await confirm.getByRole('button', { name: /Post count/ }).focus();
    await page.keyboard.press('Enter');
    await expect(confirm).toHaveCount(0);

    await openFromPalette(page, 'inventory');
    await page.getByLabel('Search stock').fill('GBLB LEDH4 01');
    await expect(page.getByRole('row', { name: /GBLB LEDH4 01/ })).toContainText('2');
  });

  test('labels: print a GRN label sheet from a posted GRN and see the preview', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    const grn = await postGrn(page, 'GBLB IND10 01', 4);
    await openFromPalette(page, 'labels');
    await expect(activeTab(page)).toHaveText(/Price tags and labels/);
    await expect(page.getByRole('combobox', { name: 'Goods received' })).toContainText(grn);
    // The sheet preview names the GRN and the label count: four units received, four labels.
    await expect(
      page.getByText(`${grn} · Ceylon Auto Distributors · Dot-matrix tag sheet · 4 labels`),
    ).toBeVisible();
    await page.keyboard.press('F8');
    await expect(page.getByText(/Printed 4 labels/)).toBeVisible();
  });
});
