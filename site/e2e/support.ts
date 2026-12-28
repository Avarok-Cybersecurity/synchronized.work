import { expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/** /healthz as a provisioned node answers it: the only substituted response in the suite. */
export async function nodeReady(page: Page): Promise<void> {
  await page.route('**/healthz', (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ v: 1, sha: 'abc1234', node: 'ready' }) }),
  );
}

/** CSP violations the page reports, collected from before its first script runs. */
export async function watchCsp(page: Page): Promise<() => Promise<string[]>> {
  await page.addInitScript(() => {
    const w = window as unknown as { __csp: string[] };
    w.__csp = [];
    document.addEventListener('securitypolicyviolation', (e) => w.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
  });
  return () => page.evaluate(() => (window as unknown as { __csp: string[] }).__csp);
}

/**
 * Nothing scrolls sideways and nothing is cut off at the viewport's edges. `scrollWidth` alone
 * is blind to what a container clips, so every visible element's box is checked
 * too (the graph canvas pans and scales by design, and the landscape's
 * lines end past its edges; both are skipped).
 */
export async function expectNoHorizontalScroll(page: Page): Promise<void> {
  const { scroll, client, offenders } = await page.evaluate(() => {
    const width = document.documentElement.clientWidth;
    const out: string[] = [];
    for (const el of document.querySelectorAll('body *')) {
      if (el.closest('.react-flow, .sr-only, .skip, .landscape path')) continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) continue;
      if (r.right > width + 1 || r.left < -1) out.push(`${el.tagName.toLowerCase()}.${el.className} ${Math.round(r.left)}..${Math.round(r.right)}`);
    }
    return { scroll: document.documentElement.scrollWidth, client: width, offenders: out.slice(0, 8) };
  });
  expect(scroll, 'the page scrolls sideways').toBeLessThanOrEqual(client);
  expect(offenders, 'elements cut off at the viewport edge').toEqual([]);
}

/** WCAG 2.1 AA, with motion settled first so contrast is read from final colours. */
export async function expectAccessible(page: Page): Promise<void> {
  await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => undefined))));
  const result = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
}

/** Controls a finger cannot hit: under 44 by 44 px, links inside a sentence aside. */
export function smallTargets(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const out: string[] = [];
    for (const el of document.querySelectorAll('a, button, input, select, textarea, [tabindex="0"]')) {
      const r = el.getBoundingClientRect();
      if (r.width === 0 || el.closest('.skip') || (el.matches('a') && el.closest('p') && !el.className)) continue;
      if (Math.round(r.width) < 44 || Math.round(r.height) < 44) out.push(`${el.textContent} ${Math.round(r.width)}x${Math.round(r.height)}`);
    }
    return out;
  });
}

/** Tabs through the whole page; returns every stop, and those that show no focus ring. */
export async function walkFocus(page: Page, key: 'Tab' | 'Alt+Tab'): Promise<{ stops: string[]; ringless: string[] }> {
  const [stops, ringless]: [string[], string[]] = [[], []];
  for (let i = 0; i < 60; i++) {
    await page.keyboard.press(key);
    const at = await page.evaluate(() => {
      const el = document.activeElement;
      if (!el || el === document.body) return null;
      const s = getComputedStyle(el);
      const ring = s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) >= 3;
      return { name: (el.textContent ?? '').trim(), ring };
    });
    // The end is the page itself, the first stop again, or (Firefox) the last one once more.
    if (!at || (i > 0 && (at.name === stops[0] || at.name === stops[i - 1]))) return { stops, ringless };
    stops.push(at.name);
    if (!at.ring) ringless.push(at.name);
  }
  throw new Error('the keyboard never left the page');
}
