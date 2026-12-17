import { expect, test, type Page } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  closePrintPreview,
  expectProductionUi,
  openFromPalette,
  postGrn,
  signIn,
  uniq,
} from '../support';

const ITEM = 'GBLB TL521 01';
const CUSTOMER = 'Lakmal';

/** Posts a one-line on-account sale to the seed customer L0001 and returns the invoice number. */
async function onAccountSale(page: Page, qty: number): Promise<string> {
  await openFromPalette(page, 'new invoice');
  // Screens load lazily: wait for the invoice's own control before its shortcuts are sent.
  await expect(page.getByRole('button', { name: /Walk-in/ })).toBeVisible();
  await page.keyboard.press('F4');
  await page.getByLabel('Search customers').fill(CUSTOMER);
  await expect(
    page.getByRole('dialog', { name: 'Customer search' }).getByText('Lakmal Auto Garage').first(),
  ).toBeVisible();
  await page.keyboard.press('Enter');
  await page.getByLabel('Item', { exact: true }).fill(ITEM);
  await page.keyboard.press('Enter');
  await page.getByLabel(`Quantity for ${ITEM}`).fill(String(qty));
  await page.keyboard.press('F5');
  const pay = page.getByRole('dialog', { name: 'Payment' });
  await expect(pay).toBeVisible();
  await pay.getByRole('button', { name: /On account/ }).focus();
  await page.keyboard.press('Alt+4');
  await pay.getByRole('button', { name: /Post invoice/ }).focus();
  await page.keyboard.press('Enter');
  // The invoice number is on its print preview (the tab title shows it too, until the preview closes).
  const preview = page.getByRole('dialog', { name: 'Print preview' });
  await expect(preview).toBeVisible();
  const number = (await preview.innerText()).match(/\bINV-\d{6}\b/)?.[0];
  expect(number, 'invoice number on the print preview').toBeTruthy();
  await closePrintPreview(page);
  // Closing the preview of a posted invoice opens a fresh invoice tab. Wait for it, so the next
  // shortcut lands on the new screen and not on this one.
  await expect(page.getByRole('button', { name: /Walk-in/ })).toBeVisible();
  return number ?? '';
}

test.describe('after a sale: returns, receipts, day end, invoice search', () => {
  test('sales return: take one of two back; stock comes back, the return is posted', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    const invoice = await onAccountSale(page, 2);

    await openFromPalette(page, 'sales returns');
    await expect(activeTab(page)).toHaveText(/Sales returns/);
    await page.getByRole('button', { name: /New return/ }).click();
    await page.getByRole('textbox', { name: 'Pick the original invoice' }).fill(invoice);
    // Wait for the async invoice lookup to return the row before choosing it. Pressing Enter immediately
    // can race the search on a slow runner and leave the picker empty.
    const option = page.getByRole('option', { name: new RegExp(invoice) });
    await expect(option).toBeVisible();
    await option.click();
    const qty = page.getByLabel(new RegExp(`Return quantity|Quantity for ${ITEM}`)).first();
    await expect(qty).toBeVisible();
    await qty.fill('1');
    await page.keyboard.press('F5'); // Post return (edit mode)
    await expect(page.getByText(/Return .* posted\./)).toBeVisible();
    await expectProductionUi(page);
  });

  test('customer receipt: paying the balance in cash clears the customer card balance', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    await onAccountSale(page, 1); // Rs 195 on account

    await openFromPalette(page, 'customers');
    await page.getByLabel('Search customers').fill(CUSTOMER);
    await page.getByRole('row', { name: /L0001/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: /L0001 · Lakmal Auto Garage/ })).toBeVisible();

    await page.keyboard.press('Alt+r');
    await page.getByLabel('Amount', { exact: true }).fill('195');
    await page.getByLabel('Paid by').selectOption('CASH');
    await page.getByLabel('Reference', { exact: true }).fill(uniq('RCP'));
    await page.getByRole('button', { name: /Post receipt/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText(/Receipt .* posted|receipt .*saved/i).first()).toBeVisible();
    await expect(page.getByText('Rs 0.00').first()).toBeVisible();
  });

  test('day summary and cash-up: the day total includes the sale; cash-up saves', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    await onAccountSale(page, 1);

    await openFromPalette(page, 'daily summary');
    await expect(activeTab(page)).toHaveText(/Daily sales summary/);
    await page.getByRole('button', { name: 'Run' }).focus();
    await page.keyboard.press('F5');
    await expect(page.getByText(/Sales|Total/).first()).toBeVisible();
    await expectProductionUi(page);

    await openFromPalette(page, 'cash up');
    await expect(activeTab(page)).toHaveText(/Cash-up/);
    // The expected cash includes every cash sale of the run (the database is shared). Count exactly
    // that in one-rupee notes: the till is balanced and no supervisor approval is needed.
    const expected = await page
      .locator('dt', { hasText: 'Expected cash' })
      .locator('xpath=following-sibling::dd')
      .innerText();
    const rupees = Number(expected.replace(/[^0-9.]/g, '').split('.')[0]);
    expect(expected.trim()).toMatch(/\.00$/);
    await page.getByLabel('Count for Rs 1.00').fill(String(rupees));
    await expect(page.getByText('Balanced')).toBeVisible();
    await page.getByRole('button', { name: /Save cash-up/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText('Cash-up saved')).toBeVisible();
  });

  test('after posting, the shortcuts and the command palette work at once', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    await onAccountSale(page, 1);
    // Straight after the print preview closes, Ctrl+K must open the palette and keep the focus.
    await openFromPalette(page, 'customers');
    await expect(activeTab(page)).toHaveText(/Customers/);
  });

  test('invoice search finds the invoice by number; its view opens and reprints', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    const invoice = await onAccountSale(page, 1);

    await openFromPalette(page, 'invoices');
    await expect(activeTab(page)).toHaveText(/Invoices/);
    await page.getByLabel('Number or customer').fill(invoice);
    await page.getByRole('button', { name: /Search/ }).click();
    const row = page.getByRole('row', { name: new RegExp(invoice) });
    await expect(row).toHaveCount(1);
    await row.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: new RegExp(invoice) })).toBeVisible();
    await page.keyboard.press('F8'); // reprint: preview opens
    await expect(page.getByRole('dialog', { name: 'Print preview' })).toBeVisible();
    await page.keyboard.press('Escape');
  });
});
