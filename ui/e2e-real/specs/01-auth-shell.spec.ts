import { expect, test } from '@playwright/test';
import {
  DEMO_USERS,
  activeTab,
  expectNoHorizontalOverflow,
  expectProductionUi,
  openFromPalette,
  signIn,
} from '../support';

const MENU = 'Main menu';

test.describe('sign-in, session and shell', () => {
  test('login screen is production-clean: no demo accounts, no prototype badge', async ({
    page,
  }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectProductionUi(page);
    await expect(page.getByText('Demo users')).toHaveCount(0);
    await expect(page.getByRole('button', { name: /Alt\+1/ })).toHaveCount(0);
  });

  test('owner signs in with the keyboard and lands on the dashboard', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await expect(page.getByRole('heading', { name: 'Hello, Demo' })).toBeVisible();
    await expect(activeTab(page)).toHaveText(/Dashboard/);
    await expectProductionUi(page);
    await expectNoHorizontalOverflow(page);
  });

  test('a wrong PIN is refused with an alert and no session is opened', async ({ page }) => {
    await page.goto('/');
    await page.getByLabel('User code').fill(DEMO_USERS.owner.code);
    await page.keyboard.press('Enter');
    await page.getByLabel('PIN or password').fill('9999');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('alert')).toContainText(/Could not sign in|PIN|not/i);
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  });

  test('a reload restores the saved session without signing in again', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await page.reload();
    await expect(page.getByRole('navigation', { name: MENU })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Hello, Demo' })).toBeVisible();
  });

  test('Ctrl+K opens a screen by name and it becomes the active tab', async ({ page }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'items');
    await expect(activeTab(page)).toHaveText(/Items/);
    // Alt+1 goes back to the dashboard tab, the first one opened.
    await page.keyboard.press('Alt+1');
    await expect(activeTab(page)).toHaveText(/Dashboard/);
  });

  test('cashier sees a restricted menu after a role switch from the lock screen', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'items');
    await expect(activeTab(page)).toHaveText(/Items/);
    const menu = page.getByRole('navigation', { name: MENU });
    await expect(menu.getByRole('button', { name: 'Settings' })).toBeVisible();

    await page.keyboard.press('Control+l');
    await expect(page.getByRole('dialog', { name: 'Screen locked' })).toBeVisible();
    await page.getByLabel('User code').fill(DEMO_USERS.cashier.code);
    await page.keyboard.press('Enter');
    await page.getByLabel('PIN or password').fill(DEMO_USERS.cashier.pin);
    await page.keyboard.press('Enter');

    await expect(page.getByRole('heading', { name: 'Hello, Kasun' })).toBeVisible();
    await expect(menu.getByRole('button', { name: 'Settings' })).toHaveCount(0);
    await expect(menu.getByRole('button', { name: 'Accounts' })).toHaveCount(0);
    // The owner's open tab belongs to the owner: the cashier does not see it.
    await expect(page.getByRole('tab', { name: /Items/ })).toHaveCount(0);
    await expectProductionUi(page);
  });

  test('sign out from the palette returns to the login screen and a reload stays signed out', async ({
    page,
  }) => {
    await signIn(page, DEMO_USERS.owner.code, DEMO_USERS.owner.pin);
    await openFromPalette(page, 'sign out');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  });
});
