// TEMPORARY: screenshots of the new screens for a visual check. Delete before merging.
import { expect, test } from '@playwright/test';
import { DEMO_USERS, openFromPalette, signIn } from '../support';

test('screenshots of the item attribute screens', async ({ page }) => {
  await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
  const shot = (name: string) => page.screenshot({ path: test.info().outputPath(`${name}.png`) });

  for (const [query, table] of [
    ['makes', 'Makes'],
    ['categories', 'Categories'],
    ['vehicles', 'Vehicle brands'],
    ['countries', 'Countries'],
  ] as const) {
    await openFromPalette(page, query);
    await expect(page.getByRole('table', { name: table })).toBeVisible();
    await shot(query);
  }
  const list = page.getByRole('combobox', { name: 'List' });
  await list.selectOption('UNIT');
  await expect(page.getByRole('row', { name: /PCS/ })).toBeVisible();
  await shot('units');
  await page.keyboard.press('Insert');
  await expect(page.getByRole('dialog', { name: 'New unit' })).toBeVisible();
  await shot('unit-dialog');
  await page.keyboard.press('Escape');

  await openFromPalette(page, 'items');
  await expect(page.getByLabel('Search items')).toBeVisible();
  await page.keyboard.press('Insert');
  const create = page.getByRole('dialog', { name: 'New item' });
  const vehicles = create.getByRole('combobox', { name: 'Vehicles' });
  await vehicles.fill('a');
  await page.keyboard.press('Enter');
  await vehicles.fill('a');
  await shot('item-create');
});
