import type { Page } from '@playwright/test';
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

const ITEM = 'GBLB TL521 01';

/** The seed has no company bank account, so the deposit needs one: created on the bank and cash accounts screen. */
async function createBankAccount(page: Page, name: string): Promise<void> {
  await openFromPalette(page, 'bank and cash accounts');
  await expect(activeTab(page)).toHaveText(/Bank and cash accounts/);
  await page.getByRole('row', { name: /Counter/ }).click(); // give the list focus so its shortcuts apply
  // The screen's shortcuts attach after its lazy mount; retry F6 until the dialog opens.
  await expect(async () => {
    await page.keyboard.press('F6'); // new bank account
    await expect(page.getByRole('dialog', { name: 'New account' })).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 10_000 });
  await page.getByLabel('Name', { exact: true }).fill(name);
  await page
    .getByRole('dialog', { name: 'New account' })
    .locator('select')
    .selectOption({ index: 1 });
  await page.getByLabel('Branch', { exact: true }).fill('Kandy');
  // Unique per account: the database is shared, and an account number must not repeat.
  await page.getByLabel('Account number').fill(String(Date.now()).slice(-10));
  await page.getByLabel('Next cheque number').fill('100001');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('row', { name: new RegExp(name) })).toBeVisible();
}

/** Posts a one-line sale to the seed customer, paid by a cheque of the full amount. Returns the cheque no. */
async function chequeSale(page: Page): Promise<string> {
  await openFromPalette(page, 'new invoice');
  await expect(activeTab(page)).toHaveText(/New invoice|Invoice/);
  await expect(page.getByLabel('Item', { exact: true })).toBeVisible();
  await page.keyboard.press('F4');
  await page.getByLabel('Search customers').fill('Lakmal');
  await expect(
    page.getByRole('dialog', { name: 'Customer search' }).getByText('Lakmal Auto Garage').first(),
  ).toBeVisible();
  await page.keyboard.press('Enter');
  await page.getByLabel('Item', { exact: true }).fill(ITEM);
  await page.keyboard.press('Enter');
  await page.getByLabel(`Quantity for ${ITEM}`).fill('1');

  const chequeNo = uniq('CHQ').slice(-8);
  await page.keyboard.press('F5');
  const pay = page.getByRole('dialog', { name: 'Payment' });
  await expect(pay).toBeVisible();
  // Move the whole amount from cash to a cheque tender.
  await pay.getByRole('row', { name: /^Cash/ }).getByRole('button').last().click();
  await page.keyboard.press('Alt+2'); // cheque tender
  await pay.getByLabel('Bank', { exact: true }).fill('Bank of Ceylon');
  await pay.getByLabel('Branch', { exact: true }).fill('Kandy');
  await pay.getByLabel('Cheque no.', { exact: true }).fill(chequeNo);
  await pay
    .getByRole('row', { name: /^Cheque/ })
    .getByRole('textbox')
    .first()
    .fill('195.00');
  await pay.getByRole('button', { name: /Post invoice/ }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Print preview' })).toBeVisible();
  await page.keyboard.press('Escape');
  // Posting opens a fresh walk-in invoice tab; let it settle before using the palette.
  await expect(page.getByText('Walk-in').first()).toBeVisible();
  return chequeNo;
}

/** Opens the cheque register and finds the cheque by its number. */
async function findCheque(page: Page, chequeNo: string) {
  await openFromPalette(page, 'cheques');
  await expect(activeTab(page)).toHaveText(/Cheques register/);
  await page.getByLabel('Cheque, party or bank').fill(chequeNo);
  await page.getByLabel('Cheque, party or bank').press('Enter');
  const row = page.getByRole('row', { name: new RegExp(chequeNo) });
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('Received');
  return row;
}

test.describe('cheques: received on a sale, deposited, cleared or returned', () => {
  test('cheque tender on a customer invoice is registered as received, deposited, then cleared', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    await createBankAccount(page, uniq('BA'));
    const chequeNo = await chequeSale(page);

    const row = await findCheque(page, chequeNo);
    await row.focus();
    await page.keyboard.press('Space'); // mark the cheque
    await page.keyboard.press('F6'); // deposit
    await expect(page.getByRole('heading', { name: 'Deposit cheques' })).toBeVisible();
    await page.getByLabel('Bank account').selectOption({ index: 0 });
    await page.getByRole('button', { name: /Deposit\s*Enter/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText('Cheque deposited.')).toBeVisible();
    await expect(row).toContainText('Deposited');

    await row.focus();
    await page.keyboard.press('F7'); // clear
    await expect(page.getByText('Cheque cleared.')).toBeVisible();
    await expect(row).toContainText('Cleared');
    await expectProductionUi(page);
  });

  test('a deposited cheque that bounces is returned: the status changes and the customer is debited', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await postGrn(page, ITEM, 10);
    await createBankAccount(page, uniq('BA'));
    const chequeNo = await chequeSale(page);

    const row = await findCheque(page, chequeNo);
    await row.focus();
    await page.keyboard.press('Space');
    await page.keyboard.press('F6');
    await page.getByLabel('Bank account').selectOption({ index: 0 });
    await page.getByRole('button', { name: /Deposit\s*Enter/ }).focus();
    await page.keyboard.press('Enter');
    await expect(row).toContainText('Deposited');

    // Return it (F8): the reason defaults to insufficient funds; a return needs no note.
    await row.focus();
    await page.keyboard.press('F8');
    const dialog = page.getByRole('dialog', { name: 'Return' });
    await expect(dialog.getByRole('heading', { name: 'Return this cheque' })).toBeVisible();
    await expect(dialog.getByLabel('Reason')).toHaveValue('INSUFFICIENT_FUNDS');
    await dialog.getByRole('button', { name: /^Return/ }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByText('Cheque returned and the customer debited.')).toBeVisible();
    await expect(row).toContainText('Returned');
    await expectProductionUi(page);
  });
});
