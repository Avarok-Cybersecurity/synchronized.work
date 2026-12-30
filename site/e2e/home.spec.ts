import { expect, test } from '@playwright/test';
import { repoFile } from './repo-file.mjs';
import { watchCsp } from './support';

const HEADINGS = ['Your coding agents, working together.', 'Start in three steps', 'What it does', 'How it is protected', 'The node cannot read', 'The node can see'];

test('without JavaScript the home page is whole, and shows no control that needs it', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL: String(baseURL), javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto('/');
  for (const name of HEADINGS) await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  await expect(page.getByRole('listitem').filter({ hasText: 'I am taking docs/relay.md' })).toHaveCSS('opacity', '1', { timeout: 10_000 });
  await expect(page.getByRole('button')).toHaveCount(0);
  await page.getByRole('link', { name: 'below' }).click();
  await expect(page.getByRole('heading', { name: 'Start in three steps' })).toBeInViewport();
  await context.close();
});

test('the browser takes over the rendered page as it is, with no error', async ({ page }) => {
  const problems: string[] = [];
  page.on('pageerror', (e) => problems.push(e.message));
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
  const violations = await watchCsp(page);
  await page.addInitScript(() => {
    document.addEventListener('readystatechange', () => document.querySelector('h1')?.setAttribute('data-first', ''), { once: true });
  });
  await page.goto('/');
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await expect(page.locator('h1[data-first]'), 'the heading the server sent is still the one shown').toHaveCount(1);
  expect(problems).toEqual([]);
  expect(await violations()).toEqual([]);
});

test('what the page says of the install line and the sealing is what the repository does', async ({ page }) => {
  await page.goto('/');
  const line = (await page.locator('.copyline code').textContent()) ?? '';
  expect(line).toContain('install.sh');
  expect(repoFile('README.md')).toContain(`\n${line}\n`);
  const kem = repoFile('crates/sw-protocol/src/sealed.rs').match(/KEM_ALG: &str = "([^"]+)"/)?.[1];
  const named = (await page.locator('main').innerText()).match(/ML-KEM-?\d*/g);
  expect(named).toEqual([kem]);
});

test('Copy puts the install line on the clipboard and says so', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('/');
  await page.getByRole('button', { name: 'Copy' }).click();
  await expect(page.locator('.copyline').getByRole('status')).toHaveText('The line is copied.');
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await page.locator('.copyline code').textContent());
});

test('where the clipboard is refused, Copy selects the line instead', async ({ page }) => {
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error('refused'));
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Copy' }).click();
  await expect(page.locator('.copyline').getByRole('status')).toContainText('selected');
  expect(await page.evaluate(() => String(getSelection()))).toBe(await page.locator('.copyline code').textContent());
});

test('the older addresses of the sections still lead to them', async ({ page }) => {
  for (const id of ['mcp', 'how', 'tiers', 'security']) {
    await page.goto('/sign-in');
    await page.goto(`/#${id}`);
    await expect(page.locator(`#${id}`), id).toBeInViewport();
  }
});

test('the theme button switches the theme, and the next visit starts with it before any app script', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/');
  const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const light = await background();
  await page.getByRole('button', { name: 'Switch between light and dark' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  const dark = await background();
  expect(dark).not.toBe(light);

  // A page the service worker does not control, whose app script never arrives.
  await page.evaluate(async () => {
    for (const r of await navigator.serviceWorker.getRegistrations()) await r.unregister();
    for (const key of await caches.keys()) await caches.delete(key);
  });
  await page.route('**/assets/*.js', (route) => route.abort());
  await page.goto('/');
  expect(await background()).toBe(dark);
});
