import { type Page, expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  closePrintPreview,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
  postGrn,
  signIn,
} from '../support';

const ITEM = 'GBLB TL521 01';

/** Adds one line to the open invoice by item code (Item field, Enter) with the given quantity. */
async function addLine(page: Page, item: string, qty: number): Promise<void> {
  await page.getByLabel('Item', { exact: true }).fill(item);
  await page.keyboard.press('Enter');
  await page.getByLabel(`Quantity for ${item}`).fill(String(qty));
}

test.describe('point of sale', () => {
  test('cash sale: stock is received, a walk-in invoice is paid in cash and posted', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);

    await openFromPalette(page, 'new invoice');
    await expect(activeTab(page)).toHaveText(/New invoice|Invoice/);
    await addLine(page, ITEM, 2);
    await expect(page.getByText('NET TOTAL')).toBeVisible();
    await expectNoHorizontalOverflow(page);

    // F5 opens the payment dialog with cash for the amount due (Rs 2 x 195 = 390).
    await page.keyboard.press('F5');
    const pay = page.getByRole('dialog', { name: 'Payment' });
    await expect(pay).toBeVisible();
    await expect(pay.getByLabel('Amount for Cash')).toHaveValue('390.00');
    await pay.getByRole('button', { name: /Post invoice/ }).focus();
    await page.keyboard.press('Enter');

    const posted = page.getByText(/INV-\d{6}|SI-\d{6}|[A-Z]{1,4}-\d{6}/).first();
    await expect(posted).toBeVisible();
    await expect(page.getByRole('dialog', { name: 'Print preview' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expectProductionUi(page);
  });

  test('sale without stock: F5 says it is not saved, Enter accepts the warning and posts', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'new invoice');
    await addLine(page, 'MBRK PLT 01', 1); // no spec receives this item

    await page.keyboard.press('F5');
    const pay = page.getByRole('dialog', { name: 'Payment' });
    await expect(pay.getByLabel('Amount for Cash')).toHaveValue('880.00');
    await page.keyboard.press('F5');
    await expect(pay.getByText(/Invoice not saved yet/)).toBeVisible();
    await expect(pay.getByRole('button', { name: /Accept warnings and post/ })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByText(/Invoice INV-\d{6} saved/)).toBeVisible();
    await closePrintPreview(page);
  });

  test('on-account sale to a customer: the balance lands on the customer card', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);

    await openFromPalette(page, 'new invoice');
    await expect(page.getByLabel('Item', { exact: true })).toBeVisible(); // invoice ready before F4
    // Choose the customer (F4 opens the customer search). Lakmal Auto Garage is a seed customer.
    await page.keyboard.press('F4');
    await page.getByLabel('Search customers').fill('Lakmal');
    await expect(
      page.getByRole('dialog', { name: 'Customer search' }).getByText('Lakmal Auto Garage').first(),
    ).toBeVisible();
    await page.keyboard.press('Enter');
    await addLine(page, ITEM, 1);

    await page.keyboard.press('F5');
    const pay = page.getByRole('dialog', { name: 'Payment' });
    await expect(pay).toBeVisible();
    await pay.getByRole('button', { name: /On account/ }).focus();
    await page.keyboard.press('Alt+4');
    await pay.getByRole('button', { name: /Post invoice/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText(/posted/i).first()).toBeVisible();
    await closePrintPreview(page);

    // The customer card shows the open balance (one line at Rs 195).
    await openFromPalette(page, 'customers');
    await page.getByLabel('Search customers').fill('Lakmal');
    await page.getByRole('row', { name: /L0001/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: /L0001 · Lakmal Auto Garage/ })).toBeVisible();
    await expect(page.getByText('Rs 195.00').first()).toBeVisible();
  });

  test('going back from payment: the net total and the cash follow the changed invoice', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'new invoice');
    await addLine(page, ITEM, 2);
    await page.keyboard.press('F5');
    const pay = page.getByRole('dialog', { name: 'Payment' });
    await expect(pay.getByLabel('Amount for Cash')).toHaveValue('390.00');
    await page.keyboard.press('Alt+3'); // a card payment, left without an amount
    await expect(pay.getByLabel(/Amount for Card/)).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(pay).toBeHidden();

    await addLine(page, 'MBRK PLT 01', 1);
    await expect(page.locator('.net')).toContainText('1,270.00');
    await page.keyboard.press('F5');
    await expect(pay.getByLabel('Amount for Cash')).toHaveValue('1,270.00');
    await expect(pay.getByLabel(/Amount for Card/)).toHaveCount(0);
  });

  test('uneven server replies: quick quantity edits still end on the right net total', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    let n = 0;
    await page.route(/sales_invoice_(save_draft|validate)/, async (route) => {
      n += 1;
      await new Promise((resolve) => setTimeout(resolve, n % 2 === 0 ? 20 : 300));
      await route.continue();
    });
    await openFromPalette(page, 'new invoice');
    await addLine(page, ITEM, 1);
    const qty = page.getByLabel(`Quantity for ${ITEM}`);
    for (const q of ['2', '10', '103', '7', '12']) {
      await qty.fill(q);
      await page.waitForTimeout(150);
    }
    await expect(page.locator('.net')).toContainText('2,340.00');
    await page.waitForTimeout(1500);
    await expect(page.locator('.net')).toContainText('2,340.00');
  });

  test('a percent discount follows a new price, and resuming an open draft returns to its tab', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'new invoice');
    await addLine(page, ITEM, 1);
    const discount = page.getByLabel(`Discount for ${ITEM}`);
    await discount.fill('10%');
    await discount.blur();
    await expect(page.locator('.net')).toContainText('175.50');
    await discount.focus();
    await discount.blur();
    // Its own price, so the drafts list has one row with this value.
    const rupees = 1000 + (Date.now() % 100_000) * 10;
    const net = (rupees * 0.9).toLocaleString('en-US', { minimumFractionDigits: 2 });
    const price = page.getByLabel(`Price for ${ITEM}`);
    await price.fill(String(rupees));
    await price.blur();
    await expect(page.locator('.net')).toContainText(net);

    const invoiceTabs = page.getByRole('tab', { name: /Invoice/ });
    const open = await invoiceTabs.count();
    await openFromPalette(page, 'parked drafts');
    await page.getByRole('row').filter({ hasText: net }).click();
    await expect(page.locator('.net')).toContainText(net);
    await expect(invoiceTabs).toHaveCount(open);
  });
});
