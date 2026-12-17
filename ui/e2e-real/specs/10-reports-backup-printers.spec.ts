import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
  signIn,
} from '../support';

test.describe('reports, backup and printers', () => {
  test('backup: a manual backup finishes and is verified before it is trusted', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'backup and restore');
    await expect(activeTab(page)).toHaveText(/Backup and restore/);
    await page.getByRole('button', { name: /Back up now/ }).click();
    await expect(page.getByText('Backup finished and verified.').first()).toBeVisible({
      timeout: 30_000,
    });
    const row = page.getByRole('row', { name: /Manual/ }).first();
    await expect(row).toContainText('Verified');
    await expect(row).toContainText('OK');
    await expectProductionUi(page);
  });

  test('reports: stock valuation and receivables ageing open from the reports index and fit the 1366 screen', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    for (const name of ['Stock valuation', 'Receivables ageing']) {
      await openFromPalette(page, 'reports');
      await expect(activeTab(page)).toHaveText(/Reports/);
      await page.getByText(name, { exact: true }).first().click();
      await expect(activeTab(page)).toHaveText(new RegExp(name));
      await expectNoHorizontalOverflow(page);
      await expectProductionUi(page);
      await page.keyboard.press('Alt+w'); // close the report tab
    }
  });

  test('report export: the stock valuation exports to CSV as a file download', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'reports');
    await page.getByText('Stock valuation', { exact: true }).first().click();
    await expect(activeTab(page)).toHaveText(/Stock valuation/);
    const download = page.waitForEvent('download');
    await page.getByRole('button', { name: /Export CSV/ }).click();
    const file = await download;
    expect(file.suggestedFilename()).toMatch(/\.csv$/i);
    await expect(page.getByText(/Exported /).first()).toBeVisible();
    await page.keyboard.press('Alt+w');
  });

  test('printers and templates screen opens without demo-only content', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'printers and templates');
    await expect(activeTab(page)).toHaveText(/Printers and templates/);
    await expectNoHorizontalOverflow(page);
    await expectProductionUi(page);
  });
});
