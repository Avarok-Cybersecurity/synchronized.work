import { expect, test } from '@playwright/test';
import { expectAccessible, expectNoHorizontalScroll, nodeReady } from './support';

const signInButton = { name: 'Sign in with Citadel' } as const;

test('the real, unprovisioned /healthz shows that sign-in opens soon', async ({ page, request }) => {
  const health = await request.get('/healthz');
  expect(health.status()).toBe(503);
  expect(await health.json()).toMatchObject({ v: 1, node: 'unprovisioned' });
  await page.goto('/sign-in');
  const box = page.locator('.sign-in');
  await expect(box).toHaveAttribute('data-health', 'unprovisioned');
  await expect(box.getByRole('status')).toContainText('Sign-in opens soon.');
  await expect(page.getByRole('button', signInButton)).toHaveCount(0);
});

test('a healthy /healthz offers sign-in, and the link carries only the four parameters', async ({ page }) => {
  await nodeReady(page);
  await page.route('https://work.avarok.net/**', (route) => route.fulfill({ status: 200, contentType: 'text/plain', body: 'issuer' }));
  await page.goto('/sign-in');
  const button = page.getByRole('button', signInButton);
  await expect(button).toBeVisible();
  await button.click();
  await page.waitForURL('https://work.avarok.net/**');
  const url = new URL(page.url());
  expect(url.pathname).toBe('/sign-in');
  expect([...url.searchParams.keys()]).toEqual(['client', 'challenge', 'state', 'return']);
  expect(url.searchParams.get('client')).toBe('synchronized.work');
  expect(url.searchParams.get('return')).toBe('https://synchronized.work/auth/return');
  expect(url.searchParams.get('challenge')).toMatch(/^[A-Za-z0-9_-]{43}$/);
});

test('a /healthz that is not the contract is never shown as open', async ({ page }) => {
  await page.route('**/healthz', (route) => route.fulfill({ status: 200, contentType: 'application/json', body: '{"node":"ready"}' }));
  await page.goto('/sign-in');
  await expect(page.locator('.sign-in')).toHaveAttribute('data-health', 'unreachable');
  await expect(page.getByRole('button', signInButton)).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Check again' })).toBeVisible();
});

test('the home page leads to sign-in, which passes WCAG AA', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('link', { name: 'Sign in', exact: true }).click();
  await expect(page).toHaveURL('/sign-in');
  await expect(page.locator('.sign-in')).toHaveAttribute('data-health', 'unprovisioned');
  await expectNoHorizontalScroll(page);
  await expectAccessible(page);
});
