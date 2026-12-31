// Helpers shared by the real-backend specs. Keyboard first: they use the same keys a clerk uses.
import { expect, type Page } from '@playwright/test';
import { DEMO_USERS } from './config';

export { DEMO_USERS };

let counter = 0;
const RUN = Date.now().toString(36).slice(-4).toUpperCase();

/**
 * A value that no other test or run uses (the database is rebuilt each run, but tests share it).
 * `uniq('ITM')` → `ITM-K3X9-07`. Keep the prefix short: some fields are limited in length.
 */
export function uniq(prefix: string): string {
  counter += 1;
  return `${prefix}${RUN}${String(counter).padStart(2, '0')}`;
}

/** Sign in through the login form (user code, then PIN), using only the keyboard. */
export async function signIn(page: Page, code: string, pin: string): Promise<void> {
  await page.goto('/');
  await page.getByLabel('User code').fill(code);
  await page.keyboard.press('Enter');
  await page.getByLabel('PIN or password').fill(pin);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('navigation', { name: 'Main menu' })).toBeVisible();
}

/** Opens a screen through the command palette (Ctrl+K), typing its name and pressing Enter. */
export async function openFromPalette(page: Page, query: string): Promise<void> {
  await page.keyboard.press('Control+k');
  const input = page.getByPlaceholder(/Type a screen, an action or an item code/);
  await expect(input).toBeVisible();
  // A screen that is still mounting can take focus from the open palette; take it back.
  await expect(async () => {
    await input.focus();
    await expect(input).toBeFocused({ timeout: 500 });
  }).toPass({ timeout: 10_000 });
  await page.keyboard.type(query);
  // Wait for the filtered list before Enter: Enter runs the first result, so it must be the match.
  await expect(page.locator('#palette-list [role=option]').first()).toBeVisible();
  await page.keyboard.press('Enter');
}

/** The active tab's label, so a test can check which screen it is on. */
export function activeTab(page: Page) {
  return page.getByRole('tablist', { name: 'Open screens' }).getByRole('tab', { selected: true });
}

/**
 * Production UI must not show prototype or demo chrome (VITE_PROTOTYPE=false, .env.production).
 * Checked on whatever is on screen now.
 */
export async function expectProductionUi(page: Page): Promise<void> {
  const text = await page.locator('body').innerText();
  expect(text, 'PROTOTYPE text in the production UI').not.toMatch(/PROTOTYPE/i);
  expect(text, 'demo badge in the production UI').not.toContain('DEMO · sample data');
  expect(text, 'sample-data note in the production UI').not.toContain('sample data');
  // Feedback comments are off until somebody switches them on (F02-FR-010).
  await expect(page.locator('.comment-button')).toHaveCount(0);
}

/** No page-level horizontal scrolling at the suite's 1366 px viewport (plan §8). */
export async function expectNoHorizontalOverflow(page: Page): Promise<void> {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow, 'page scrolls sideways').toBeLessThanOrEqual(0);
}

/** Money as the UI prints it: `Rs 1,234.50`. Used to read a tile or a total back. */
export function rs(cents: number): string {
  const sign = cents < 0 ? '-' : '';
  const abs = Math.abs(cents);
  const whole = Math.floor(abs / 100).toLocaleString('en-US');
  return `${sign}Rs ${whole}.${String(abs % 100).padStart(2, '0')}`;
}

/**
 * Receives `qty` of one item from the seed supplier S001 and posts the GRN (the stock comes from
 * here: the seed has no opening stock). Returns the GRN number, e.g. `GRN-000003`.
 * The posted print preview is closed (Escape) so the caller starts from a clean screen.
 */
export async function postGrn(page: Page, item: string, qty: number): Promise<string> {
  await openFromPalette(page, 'new grn');
  await expect(page.getByRole('button', { name: 'Choose supplier F4' })).toBeVisible();
  await page.keyboard.press('F4');
  await page.getByLabel('Search suppliers').fill('Ceylon');
  await expect(
    page.getByRole('dialog', { name: 'Supplier search' }).getByText('Ceylon Auto Distributors'),
  ).toBeVisible();
  await page.keyboard.press('Enter');
  await page.getByLabel('Supplier invoice no.').fill(uniq('SI'));
  await page.getByLabel('Item', { exact: true }).fill(item);
  await page.keyboard.press('Enter');
  await page.getByLabel(`Quantity for ${item}`).fill(String(qty));
  await page.keyboard.press('F5');
  const posted = page.getByText(/GRN-\d{6} POSTED/);
  await expect(posted).toBeVisible();
  const number = ((await posted.innerText()).split(' ')[0] ?? '').trim();
  await closePrintPreview(page);
  return number;
}

/**
 * Waits for the print preview that a posting opens, then closes it with Escape. A preview is modal:
 * until it is closed, the palette and the shortcuts do not respond.
 */
export async function closePrintPreview(page: Page): Promise<void> {
  const preview = page.getByRole('dialog', { name: 'Print preview' });
  await expect(preview).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(preview).toHaveCount(0);
}
