import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectProductionUi,
  openFromPalette,
  signIn,
  uniq,
} from '../support';

test.describe('payment and receipt vouchers', () => {
  test('payment voucher (PV): paid from cash to a payee, posted and listed in the register', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'payment voucher');
    await expect(activeTab(page)).toHaveText(/Payment voucher/);
    await expect(page.getByRole('heading', { name: 'Payment voucher (PV)' })).toBeVisible();

    const narration = uniq('PV');
    // Paid from: the first cash or bank account in the list (the seed has a cash account).
    await page
      .locator('label', { hasText: 'Paid from' })
      .locator('select')
      .selectOption({ index: 1 });
    await page.getByLabel('Amount', { exact: true }).first().fill('750.00');
    const payee = `E2E Stationers ${narration}`;
    await page.getByLabel('Payee', { exact: true }).fill(payee);
    await page.getByLabel('Narration', { exact: true }).fill(narration);
    // The expense line: the payment goes to sundry expenses (the cash account is the credit side).
    const lines = page.getByRole('table', { name: 'Lines' }).locator('tbody tr');
    await lines.nth(0).getByLabel('Account').selectOption({ label: '6990 Sundry expenses' });
    await lines.nth(0).getByLabel('Amount', { exact: true }).fill('750.00');
    await page.keyboard.press('F7'); // post
    await expect(page.getByText(/Voucher .* posted/).first()).toBeVisible();
    await expectProductionUi(page);

    // The register lists the voucher by its payee.
    const row = page.getByRole('row', { name: new RegExp(payee) });
    await expect(row).toHaveCount(1);
  });

  test('receipt voucher (RV): received into cash from a payer, posted', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'receipt voucher');
    await expect(activeTab(page)).toHaveText(/Receipt voucher/);
    await expect(page.getByRole('heading', { name: 'Receipt voucher (RV)' })).toBeVisible();

    const narration = uniq('RV');
    await page
      .locator('label', { hasText: 'Received into' })
      .locator('select')
      .selectOption({ index: 1 });
    await page.getByLabel('Amount', { exact: true }).first().fill('300.00');
    await page.getByLabel('Received from', { exact: true }).fill(`E2E Payer ${narration}`);
    await page.getByLabel('Narration', { exact: true }).fill(narration);
    const lines = page.getByRole('table', { name: 'Lines' }).locator('tbody tr');
    await lines.nth(0).getByLabel('Account').selectOption({ label: '4900 Other income' });
    await lines.nth(0).getByLabel('Amount', { exact: true }).fill('300.00');
    await page.keyboard.press('F7');
    await expect(page.getByText(/Voucher .* posted/).first()).toBeVisible();
    await expectProductionUi(page);
  });
});
