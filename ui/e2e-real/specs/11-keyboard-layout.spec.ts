import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
  signIn,
} from '../support';

/** Key screens reached only by keyboard (palette, then Escape closes the tab). Each must fit 1366 x 728. */
const SCREENS: { query: string; tab: RegExp }[] = [
  { query: 'items', tab: /Items/ },
  { query: 'makes', tab: /Makes/ },
  { query: 'categories', tab: /Categories/ },
  { query: 'vehicles', tab: /Vehicles/ },
  { query: 'countries', tab: /Countries, units and banks/ },
  { query: 'inventory', tab: /Inventory/ },
  { query: 'goods received', tab: /Goods received/ },
  { query: 'invoices', tab: /Invoices/ },
  { query: 'cheques', tab: /Cheques register/ },
  { query: 'general journal', tab: /General journal/ },
  { query: 'periods and year-end', tab: /Periods and year-end/ },
  { query: 'backup and restore', tab: /Backup and restore/ },
];

test.describe('keyboard-only navigation and layout', () => {
  test('every key screen opens from the palette, fits 1366 wide, and closes with Escape', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    for (const { query, tab } of SCREENS) {
      await openFromPalette(page, query);
      await expect(activeTab(page)).toHaveText(tab);
      await expectNoHorizontalOverflow(page);
      await expectProductionUi(page);
      await page.locator('#screen-area').focus(); // Escape closes the tab only when focus is not in a field
      await page.keyboard.press('Escape');
      await expect(activeTab(page)).not.toHaveText(tab);
    }
  });

  test('dashboard tiles and the palette work with the keyboard alone', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await expect(page.getByText(/Hello, Demo/)).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await page.keyboard.press('Control+k');
    const input = page.getByPlaceholder(/Type a screen, an action or an item code/);
    await expect(input).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(input).toHaveCount(0);
  });
});
