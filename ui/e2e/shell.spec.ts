import { expect, test } from '@playwright/test';

// Plan §10 slice 1: login → Ctrl+K "items" → tab opens → Ctrl+L → PIN as another user.
// Run with `pnpm e2e` (needs `pnpm exec playwright install chromium` once). Not part of `pnpm test`.
test('keyboard-only shell flow at 1366×728', async ({ page }) => {
  await page.goto('/?reset=1');
  await page.getByLabel('User code').fill('CASH');
  await page.keyboard.press('Enter');
  await page.getByLabel('PIN or password').fill('3333');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Hello, Kasun' })).toBeVisible();

  // No page-level scrolling at 1366 (plan §8).
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);

  await page.keyboard.press('Control+k');
  await page.keyboard.type('items');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('tab', { name: /Items/ })).toHaveAttribute('aria-selected', 'true');

  await page.keyboard.press('Control+l');
  await page.getByLabel('User code').fill('STORE');
  await page.getByLabel('PIN or password').fill('4444');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Hello, Ranjith' })).toBeVisible();
  await expect(page.getByRole('tab', { name: /Items/ })).toHaveCount(0);
});

test('theme toggle and screenshots in both themes', async ({ page }) => {
  await page.goto('/?reset=1');
  await page.getByLabel('User code').fill('OWNER');
  await page.keyboard.press('Enter');
  await page.getByLabel('PIN or password').fill('1111');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Hello/ })).toBeVisible();
  await page.screenshot({ path: 'test-results/dashboard-light.png' });
  await page.keyboard.press('Control+k');
  await page.keyboard.type('theme');
  await page.keyboard.press('Enter');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.screenshot({ path: 'test-results/dashboard-dark.png' });
});
