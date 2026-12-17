import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectProductionUi,
  openFromPalette,
  signIn,
  uniq,
} from '../support';

test.describe('accounting: journal post and reverse, periods, bank reconciliation', () => {
  test('general journal: a balanced JV posts, then a posted JV reverses with a reason', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'general journal');
    await expect(activeTab(page)).toHaveText(/General journal/);
    await expect(
      page.getByText('Balanced').or(page.getByText('Out of balance')).first(),
    ).toBeVisible();

    const narration = uniq('JV');
    await page.getByLabel('Narration').fill(narration);
    const rows = page.getByRole('table', { name: 'Journal lines' }).locator('tbody tr');
    await rows.nth(0).getByLabel('Account').selectOption({ index: 1 });
    await rows.nth(0).getByLabel('Debit', { exact: true }).fill('500.00');
    await rows.nth(1).getByLabel('Account').selectOption({ index: 2 });
    await rows.nth(1).getByLabel('Credit', { exact: true }).fill('500.00');
    await page.keyboard.press('F7'); // post
    await expect(page.getByText(/Journal .* posted/).first()).toBeVisible();

    const row = page.getByRole('row', { name: new RegExp(narration) });
    await expect(row).toHaveCount(1);
    // The register acts on its selected row: select the new journal by clicking it (focus alone does not move the selection).
    await row.click();
    await page.keyboard.press('F8'); // reverse
    await expect(page.getByRole('dialog', { name: 'Reverse this journal' })).toBeVisible();
    await page.getByLabel('Reason for reversal').fill('Keyed to the wrong account');
    await page.keyboard.press('F2'); // confirm reversal
    await expect(page.getByText(/reversed|Reversed/).first()).toBeVisible();
    await expect(row).toContainText('Reversed');
    await expectProductionUi(page);
  });

  test('periods and year-end screen opens read-only; bank reconciliation opens', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'periods and year-end');
    await expect(activeTab(page)).toHaveText(/Periods and year-end/);
    await expectProductionUi(page);

    await openFromPalette(page, 'bank reconciliation');
    await expect(activeTab(page)).toHaveText(/Bank reconciliation/);
    await expectProductionUi(page);
  });
});
