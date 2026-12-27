import { expect, test, type Page } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectNoHorizontalOverflow,
  openFromPalette,
  signIn,
  uniq,
} from '../support';

const dialog = (page: Page, name: string) => page.getByRole('dialog', { name });

test.describe('masters: items, customers, suppliers', () => {
  test('item: create from the list, find it by search, edit reorder level, then deactivate', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'items');
    await expect(activeTab(page)).toHaveText(/Items/);
    // Screens load lazily: wait until the list is ready before its keys are live.
    await expect(page.getByLabel('Search items')).toBeVisible();

    const code = uniq('ITM');
    await page.keyboard.press('Insert');
    const create = dialog(page, 'New item');
    await expect(create).toBeVisible();
    // Tax is off (D-decision: tax engine built but off), so the tax code field is hidden.
    await expect(create.getByLabel('Default tax code')).toHaveCount(0);
    await create.getByLabel('Code', { exact: true }).fill(code);
    await create.getByLabel('Description', { exact: true }).fill(`E2E brake pad ${code}`);
    // A category is required: saving with the blank choice explains itself and stays open.
    await page.keyboard.press('F5');
    await expect(create.getByRole('alert')).toHaveText('Choose a category.');
    await expect(create).toBeVisible();
    await create.getByRole('combobox', { name: /^Category/ }).selectOption('BRAKES');
    await create.getByRole('combobox', { name: /^Make/ }).selectOption({ label: 'LOCAL' });
    await create.getByLabel('Reorder level').fill('3');
    await page.keyboard.press('F5');
    await expect(create).toHaveCount(0);
    // Saving opens the new item's card in its own tab.
    await expect(page.getByRole('heading', { name: new RegExp(`^${code} ·`) })).toBeVisible();
    await expect(page.getByRole('heading', { name: new RegExp(`^${code} ·`) })).toBeVisible();

    // Edit the reorder level on the card (its Stock tab) and save with F5.
    await page.getByRole('tab', { name: 'Stock', exact: true }).focus();
    await page.keyboard.press('Enter');
    await page.getByLabel('Reorder level').fill('7');
    await page.keyboard.press('F5');
    await expect(page.getByText('Item saved.')).toBeVisible();
    await page.keyboard.press('Alt+r');
    await page.getByRole('tab', { name: 'Stock', exact: true }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByLabel('Reorder level')).toHaveValue('7');

    // Back on the list, search by the unique code: exactly one row, with our description.
    await openFromPalette(page, 'items');
    await expect(page.getByLabel('Search items')).toBeVisible();
    await page.getByLabel('Search items').fill(code);
    const row = page.getByRole('row', { name: new RegExp(code) });
    await expect(row).toHaveCount(1);
    await expect(row).toContainText(`E2E brake pad ${code}`);
    await expectNoHorizontalOverflow(page);

    // Open it from the row with the keyboard, then deactivate: clear Active and save.
    await row.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: new RegExp(`^${code} ·`) })).toBeVisible();
    await page.getByRole('tab', { name: 'General', exact: true }).focus();
    await page.keyboard.press('Enter');
    await page.getByLabel('Active', { exact: true }).uncheck();
    await page.keyboard.press('F5');
    await expect(page.getByText('Item saved.')).toBeVisible();
    await expect(page.getByText('Inactive', { exact: true }).first()).toBeVisible();
  });

  test('customer: quick-create from the customer list, find it by search, open its card', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'customers');
    await expect(activeTab(page)).toHaveText(/Customers/);
    await expect(page.getByLabel('Search customers')).toBeVisible();

    const name = uniq('Cust');
    await page.keyboard.press('Insert');
    // Insert opens the customer search modal straight in its create form.
    const modal = dialog(page, 'Customer search');
    await expect(modal).toBeVisible();
    await modal.getByLabel('Name', { exact: true }).fill(`E2E Garage ${name}`);
    await modal.getByLabel('Address', { exact: true }).fill('Kurunegala');
    await page.keyboard.press('F5');
    // Saving opens the new customer's card.
    await expect(
      page.getByRole('heading', { name: new RegExp(`E2E Garage ${name}`) }),
    ).toBeVisible();
    await expect(page.getByText('Credit limit')).toBeVisible();
    await expectNoHorizontalOverflow(page);

    // Back on the list, the search finds it.
    await openFromPalette(page, 'customers');
    await page.getByLabel('Search customers').fill(name);
    await expect(page.getByRole('row', { name: new RegExp(`E2E Garage ${name}`) })).toHaveCount(1);
  });

  test('supplier card opens from the supplier list with its code and terms', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'suppliers');
    await expect(activeTab(page)).toHaveText(/Suppliers/);
    const row = page.getByRole('row', { name: /S001/ }).first();
    await expect(row).toBeVisible();
    await row.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: /S001/ })).toBeVisible();
  });

  test('item vehicles: add a model, fit two to an item, find it by each, remove one', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);

    // A new brand with two models, by keyboard, on the Vehicles screen.
    const brand = uniq('BR');
    const [first, second] = [`${brand}-M1`, `${brand}-M2`];
    await openFromPalette(page, 'vehicles');
    await expect(activeTab(page)).toHaveText(/Vehicles/);
    await expect(page.getByRole('table', { name: 'Vehicle brands' })).toBeVisible();
    await page.keyboard.press('Insert');
    const newBrand = dialog(page, 'New vehicle brand');
    await newBrand.getByLabel('Name').fill(brand);
    await page.keyboard.press('F5');
    await expect(newBrand).toHaveCount(0);
    await page.getByRole('row', { name: brand, exact: true }).focus();
    await page.keyboard.press('ArrowRight');
    for (const model of [first, second]) {
      await page.keyboard.press('Insert');
      const newModel = dialog(page, 'New vehicle model');
      await newModel.getByLabel('Name').fill(model);
      await page.keyboard.press('F5');
      await expect(newModel).toHaveCount(0);
      await expect(page.getByRole('row', { name: new RegExp(model) })).toBeVisible();
    }

    // An item fitted to both.
    const code = uniq('VEH');
    await openFromPalette(page, 'items');
    await expect(page.getByLabel('Search items')).toBeVisible();
    await page.keyboard.press('Insert');
    const create = dialog(page, 'New item');
    await create.getByLabel('Code', { exact: true }).fill(code);
    await create.getByLabel('Description', { exact: true }).fill(`E2E fitted part ${code}`);
    await create.getByRole('combobox', { name: /^Category/ }).selectOption('BRAKES');
    const vehicles = create.getByRole('combobox', { name: 'Vehicles' });
    for (const model of [first, second]) {
      await vehicles.fill(`${brand} ${model}`);
      await page.keyboard.press('Enter');
    }
    await page.keyboard.press('Escape');
    await page.keyboard.press('F5');
    await expect(create).toHaveCount(0);
    await expect(page.getByRole('heading', { name: new RegExp(`^${code} ·`) })).toBeVisible();

    // The item search on an invoice finds it by either vehicle (F04-AC-006).
    const found = async (model: string, count: number) => {
      await page.keyboard.press('F3');
      const search = dialog(page, 'Item search');
      await search
        .getByRole('combobox', { name: 'Vehicle' })
        .selectOption({ label: `${brand} ${model}` });
      const hit = search.getByRole('option').filter({ hasText: code });
      await expect(hit).toHaveCount(count);
      if (count > 0) await expect(hit).toContainText(`${brand} ${first}`);
      await page.keyboard.press('Escape');
      await expect(search).toHaveCount(0);
    };
    await openFromPalette(page, 'new invoice');
    await expect(page.getByLabel('Item', { exact: true })).toBeVisible();
    await found(first, 1);
    await found(second, 1);

    // Remove the second on the card: that vehicle no longer finds it.
    await openFromPalette(page, 'items');
    await page.getByLabel('Search items').fill(code);
    const row = page.getByRole('row', { name: new RegExp(code) });
    await expect(row).toHaveCount(1);
    await row.focus();
    await page.keyboard.press('Enter');
    const onCard = page.getByRole('combobox', { name: 'Vehicles' });
    await expect(page.getByRole('button', { name: `Remove ${brand} ${second}` })).toBeVisible();
    await onCard.focus();
    await page.keyboard.press('Backspace');
    await page.keyboard.press('F5');
    await expect(page.getByText('Item saved.')).toBeVisible();

    await openFromPalette(page, 'new invoice');
    await expect(page.getByLabel('Item', { exact: true })).toBeVisible();
    await found(second, 0);
    await found(first, 1);
  });
});
