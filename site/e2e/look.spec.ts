import { expect, test } from '@playwright/test';
import { expectAccessible, expectNoHorizontalScroll, smallTargets, walkFocus } from './support';
import { worstContrast } from './contrast';

// How the home page looks, measured at every width it is made for. Runs in one project.
const WIDTHS = [1440, 768, 390, 320];
const PHONE_AND_TABLET = 768;
const AA = 4.5;

for (const scheme of ['light', 'dark'] as const) {
  for (const width of WIDTHS) {
    test(`${width} px, ${scheme}: legible at the worst spot, nothing cut off, every target large enough`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
      await page.goto('/');
      await expectNoHorizontalScroll(page);
      if (width <= PHONE_AND_TABLET) expect(await smallTargets(page)).toEqual([]);
      const worst = await worstContrast(page, 'body', true);
      expect(worst.ratio, worst.text).toBeGreaterThanOrEqual(AA);
      await expectAccessible(page);
    });
  }

  test(`${scheme}: the navigation stays legible over whatever scrolls under it`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await page.goto('/');
    const end = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
    for (let step = 0; step < 8; step++) {
      await page.evaluate((y) => scrollTo(0, y), (end * step) / 7);
      await expect(page.locator('.topnav')).toBeInViewport({ ratio: 1 });
      const worst = await worstContrast(page, '.topnav', false);
      expect(worst.ratio, `${worst.text}, step ${step}`).toBeGreaterThanOrEqual(AA);
    }
  });
}

test('the keyboard starts at the skip link, reaches every control and always shows where it is', async ({ page, browserName }) => {
  await page.goto('/');
  const { stops, ringless } = await walkFocus(page, browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  expect(stops[0]).toBe('Skip to content');
  for (const name of ['synchronized.work', 'Start', 'Switch between light and dark', 'Get started', 'Copy', 'Source', 'Demo', 'Sign in']) expect(stops).toContain(name);
  expect(ringless).toEqual([]);
});

test('the picture moves, unless less motion is asked for: then nothing does and every note is there', async ({ page }) => {
  const running = () => page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').length);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  expect(await running()).toBeGreaterThan(0);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  expect(await running()).toBe(0);
  for (const note of await page.locator('.live-notes li').all()) await expect(note).toHaveCSS('opacity', '1');
});

test('less transparency: every glass surface is solid and nothing is blurred', async ({ page }) => {
  const surfaces = () =>
    page.locator('.glass').evaluateAll((all) =>
      all.map((el) => {
        const s = getComputedStyle(el);
        const translucent = /rgba\([^)]*, 0?\.\d+\)/.test(s.backgroundImage === 'none' ? s.backgroundColor : s.backgroundImage);
        return translucent || (s.backdropFilter !== 'none' && s.backdropFilter !== '') ? 'glass' : 'solid';
      }),
    );
  await page.goto('/');
  expect(new Set(await surfaces())).toEqual(new Set(['glass']));
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-transparency', value: 'reduce' }] });
  expect(new Set(await surfaces())).toEqual(new Set(['solid']));
});
