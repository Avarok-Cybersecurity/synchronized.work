import type { Page } from '@playwright/test';

// The contrast of text on glass, which axe leaves undecided: every line of text against the worst
// pixel of the picture behind it. The text alone is hidden, the page is pictured, and the pixels
// are read in a blank page (the site's CSP allows no picture that is not its own).

interface TextBox { text: string; color: string; x: number; y: number; w: number; h: number }
export interface Worst { ratio: number; text: string }

const inkOf = (page: Page, scope: string, wholePage: boolean): Promise<TextBox[]> =>
  page.evaluate(({ scope, wholePage }) => {
    const [dx, dy] = wholePage ? [scrollX, scrollY] : [0, 0];
    const out: TextBox[] = [];
    for (const root of document.querySelectorAll(scope)) {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let n = walker.nextNode(); n; n = walker.nextNode()) {
        const parent = n.parentElement;
        if (!parent || !n.nodeValue?.trim() || parent.closest('.sr-only, .skip')) continue;
        const range = document.createRange();
        range.selectNodeContents(n);
        for (const b of range.getClientRects()) {
          if (b.width > 1 && b.height > 1) out.push({ text: n.nodeValue.trim().slice(0, 40), color: getComputedStyle(parent).color, x: b.left + dx, y: b.top + dy, w: b.width, h: b.height });
        }
      }
    }
    return out;
  }, { scope, wholePage });

const HIDE_TEXT = '* { -webkit-text-fill-color: transparent !important; text-decoration-color: transparent !important; }';

async function pictureWithoutText(page: Page, fullPage: boolean): Promise<string> {
  await page.evaluate((css) => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    document.adoptedStyleSheets = [sheet];
  }, HIDE_TEXT);
  const png = await page.screenshot({ fullPage, scale: 'css' });
  await page.evaluate(() => { document.adoptedStyleSheets = []; });
  return png.toString('base64');
}

/** The lowest contrast of any line of text inside `scope`: of the whole page, or as scrolled now. */
export async function worstContrast(page: Page, scope: string, wholePage: boolean): Promise<Worst> {
  // The picture first: on Linux, taking one makes Chromium break some lines anew, and they stay so.
  const png = await pictureWithoutText(page, wholePage);
  const boxes = await inkOf(page, scope, wholePage);
  const blank = await page.context().newPage();
  try {
    return await blank.evaluate(async ({ boxes, png }) => {
      const bytes = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
      const image = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
      const ctx = new OffscreenCanvas(image.width, image.height).getContext('2d', { willReadFrequently: true });
      if (!ctx) throw new Error('no 2d context');
      ctx.drawImage(image, 0, 0);
      const channel = (c: number) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4);
      const light = (r: number, g: number, b: number) => 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
      if (boxes.length === 0) return { ratio: 0, text: 'no text was found' };
      let worst = { ratio: Infinity, text: '' };
      for (const box of boxes) {
        const rgb = box.color.match(/^rgb\((\d+), (\d+), (\d+)\)$/);
        if (!rgb) return { ratio: 0, text: `${box.text}: text must be one solid colour, not ${box.color}` };
        const ink = light(Number(rgb[1]), Number(rgb[2]), Number(rgb[3]));
        const [x, y] = [Math.max(0, Math.floor(box.x)), Math.max(0, Math.floor(box.y))];
        const [w, h] = [Math.min(image.width, Math.ceil(box.x + box.w)) - x, Math.min(image.height, Math.ceil(box.y + box.h)) - y];
        if (w < 1 || h < 1) continue;
        const { data } = ctx.getImageData(x, y, w, h);
        for (let i = 0; i < data.length; i += 4) {
          const behind = light(data[i] ?? 0, data[i + 1] ?? 0, data[i + 2] ?? 0);
          const ratio = (Math.max(ink, behind) + 0.05) / (Math.min(ink, behind) + 0.05);
          if (ratio < worst.ratio) worst = { ratio, text: box.text };
        }
      }
      return worst;
    }, { boxes, png });
  } finally {
    await blank.close();
  }
}
