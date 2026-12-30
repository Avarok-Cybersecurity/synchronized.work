/** What the stories have in common: reading the page, and its pictures. */
import { join } from 'node:path';

export const CODE = 'K7QM-2XRA';
export const SIZES = [
  ['1440', { viewport: { width: 1440, height: 900 } }],
  ['768', { viewport: { width: 768, height: 1024 } }],
  ['390', { viewport: { width: 390, height: 844 } }],
];
export const said = (step) => console.log(`  ok   ${step}`);
/** The notes in what `pad inbox` prints. */
export const notes = (inbox) => {
  const found = [];
  const walk = (v) => {
    if (typeof v !== 'object' || v === null) return;
    if (typeof v.note_id === 'string') found.push(v);
    Object.values(v).forEach(walk);
  };
  walk(JSON.parse(inbox));
  return found;
};
/** The first answer that is one, asked for up to 30 s. */
export const until = async (ask) => {
  for (let left = 60; ; left--) {
    const answer = await ask();
    if (answer !== undefined) return answer;
    if (left === 0) throw new Error('no answer in 30 s');
    await new Promise((f) => setTimeout(f, 500));
  }
};
export const see = (tab, words) => tab.getByText(words, { exact: false }).first().waitFor({ timeout: 30_000 });

/** A control the app drew on its board. */
export const region = (tab, name) => tab.getByTestId('app-region-overlay').getByRole('button', { name, exact: true });

/** One state at every size, in light and dark. */
export const camera = (tab, shots) => async (name) => {
  for (const [size, { viewport }] of SIZES) for (const theme of ['light', 'dark']) {
    await tab.setViewportSize(viewport);
    await tab.evaluate((t) => window.__page.look(t), theme);
    await tab.evaluate(() => Promise.all([document.fonts.ready, ...document.getAnimations().map((a) => a.finished.catch(() => undefined))]));
    await tab.screenshot({ path: join(shots, `${name}-${size}-${theme}.png`) });
  }
  await tab.setViewportSize(SIZES[0][1].viewport);
};

/** Types a project's link code on the app's board, and goes back to the conversation. */
export async function link(tab, machine, project) {
  const { code } = JSON.parse(await machine('spark', 'link-code', '--project', project));
  await tab.getByRole('button', { name: 'Project board' }).click();
  await region(tab, 'Link').waitFor();
  await tab.getByTestId('app-zone-canvas').focus();
  await tab.keyboard.type(code, { delay: 60 });
  await tab.keyboard.press('Enter');
  await region(tab, 'Link').waitFor({ state: 'detached' });
  await region(tab, 'Your machines').focus();
  await tab.keyboard.press('Enter');
}
