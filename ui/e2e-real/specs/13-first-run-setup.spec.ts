// First run on a fresh, unseeded database (F01-AC-001, F01-FR-001). This spec starts its own server
// (fresh.ts, its own port and data dir); the seeded run every other spec uses is not touched.
import { expect, test } from '@playwright/test';
import { FRESH_BASE_URL } from '../config';
import { startFreshServer, stopFreshServer } from '../fresh';
import {
  activeTab,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
} from '../support';

const OWNER = { code: 'BOSS', name: 'Nadee Perera', secret: '2468', password: 'secret1' };
const MENU = 'Main menu';

test.describe('first run on a fresh database', () => {
  test.use({ baseURL: FRESH_BASE_URL });

  test.beforeAll(async () => {
    await startFreshServer();
  });
  test.afterAll(async () => {
    await stopFreshServer();
  });

  test('an empty database opens on Owner set-up, with no sign-in and no demo accounts', async ({
    page,
  }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Set up the Owner account' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Sign in' })).toHaveCount(0);
    await expect(page.getByLabel('PIN or password')).toHaveCount(0);
    await expect(page.getByText('Demo users')).toHaveCount(0);
    // The user code has the focus, so a clerk can start typing at once.
    await expect(page.getByLabel('User code')).toBeFocused();
    await expectProductionUi(page);
    await expectNoHorizontalOverflow(page);
  });

  test('the Owner is created from the keyboard, the recovery code is shown, then the dashboard opens', async ({
    page,
  }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Set up the Owner account' })).toBeVisible();

    // Keyboard only: Enter moves to the next field.
    await page.keyboard.type(OWNER.code);
    await page.keyboard.press('Enter');
    await page.keyboard.type(OWNER.name);
    await page.keyboard.press('Enter');
    // The business type keeps its default, a vehicle parts shop (F01-FR-012).
    await expect(page.getByLabel('Business type')).toBeFocused();
    await page.keyboard.press('Enter');

    // A short password and a short PIN are refused on the spot, with the reason on the field.
    await page.keyboard.type('123');
    await page.keyboard.press('Enter');
    await page.keyboard.type('123');
    await page.keyboard.press('Enter');
    await page.keyboard.type('12');
    await page.keyboard.press('Enter');
    await page.keyboard.type('12');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('alert')).toContainText('Check the highlighted fields.');
    await expect(page.getByText('The password must be at least 6 characters.')).toBeVisible();
    await expect(page.getByText('The PIN must be 4–6 digits.')).toBeVisible();

    // Fix the two secrets and create the account (the last Enter submits).
    await page.getByLabel('Password', { exact: true }).fill(OWNER.password);
    await page.getByLabel('Confirm password').fill(OWNER.password);
    await page.getByLabel('PIN', { exact: true }).fill(OWNER.secret);
    await page.getByLabel('Confirm PIN').fill(OWNER.secret);
    await page.keyboard.press('Enter');

    // The one-time recovery code is shown before the dashboard; Continue waits for the owner's tick.
    await expect(page.getByRole('heading', { name: 'Owner account created' })).toBeVisible();
    const code = page.getByTestId('recovery-code');
    await expect(code).toHaveText(/^[A-Z0-9]{4}(-[A-Z0-9]{4}){3}$/);
    await expect(page.getByRole('navigation', { name: MENU })).toHaveCount(0);

    const continueButton = page.getByRole('button', { name: 'Continue to Storeline' });
    await expect(continueButton).toBeDisabled();
    await page.getByRole('checkbox').check();
    await expect(continueButton).toBeEnabled();
    await continueButton.click();

    await expect(page.getByRole('navigation', { name: MENU })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Hello, Nadee' })).toBeVisible();
    await expect(activeTab(page)).toHaveText(/Dashboard/);
    await expectProductionUi(page);

    // A reload restores the Owner's session: no set-up form, no sign-in.
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Hello, Nadee' })).toBeVisible();

    // The Owner has every module: Settings is in the menu.
    const menu = page.getByRole('navigation', { name: MENU });
    await expect(menu.getByRole('button', { name: 'Settings' })).toBeVisible();
  });

  test('after the first sign-out, the created Owner signs in on the normal sign-in screen', async ({
    page,
  }) => {
    // A new browser context: nothing is saved, and the database now has an Owner.
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Set up the Owner account' })).toHaveCount(0);
    await page.getByLabel('User code').fill(OWNER.code);
    await page.keyboard.press('Enter');
    await page.getByLabel('PIN or password').fill(OWNER.secret);
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { name: 'Hello, Nadee' })).toBeVisible();

    await openFromPalette(page, 'sign out');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await page.getByLabel('User code').fill(OWNER.code);
    await page.keyboard.press('Enter');
    await page.getByLabel('PIN or password').fill(OWNER.secret);
    await page.keyboard.press('Enter');

    await expect(page.getByRole('heading', { name: 'Hello, Nadee' })).toBeVisible();
    await expectProductionUi(page);
  });
});
