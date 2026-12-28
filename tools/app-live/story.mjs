/** What a person does and sees, step by step. */
import assert from 'node:assert/strict';
import { join } from 'node:path';

const CODE = 'K7QM-2XRA';
const SIZES = [
  ['1440', { viewport: { width: 1440, height: 900 } }],
  ['768', { viewport: { width: 768, height: 1024 } }],
  ['390', { viewport: { width: 390, height: 844 } }],
];
const said = (step) => console.log(`  ok   ${step}`);
const see = (tab, words) => tab.getByText(words, { exact: false }).first().waitFor({ timeout: 30_000 });

export async function story({ open, machine, shots }) {
  const { tab, lose } = await open(SIZES[0][1]);
  /** One state at every size, in light and dark. */
  const shot = async (name) => {
    for (const [size, { viewport }] of SIZES) for (const theme of ['light', 'dark']) {
      await tab.setViewportSize(viewport);
      await tab.evaluate((t) => window.__page.look(t), theme);
      await tab.evaluate(() => Promise.all([document.fonts.ready, ...document.getAnimations().map((a) => a.finished.catch(() => undefined))]));
      await tab.screenshot({ path: join(shots, `${name}-${size}-${theme}.png`) });
    }
    await tab.setViewportSize(SIZES[0][1].viewport);
  };
  await see(tab, 'See your machines talk');
  await see(tab, 'Whoever controls this computer account can read them');
  await shot('1-first-visit');
  said('the app opens on what signing in does');

  await tab.getByRole('button', { name: 'Sign in', exact: true }).click();
  await see(tab, 'Approve this app');
  await shot('2-approve');
  await tab.getByLabel('Code from that page').fill('AAAA-AAAA');
  await tab.getByRole('button', { name: 'Continue' }).click();
  await see(tab, 'That code is not known');
  await tab.getByLabel('Code from that page').fill(CODE);
  await tab.getByRole('button', { name: 'Continue' }).click();
  await see(tab, 'Only you see this.');
  await see(tab, 'No notes since');
  await see(tab, 'spark');
  await shot('3-signed-in-empty');
  said('a wrong code is said, the right one signs in, and both machines are there');

  await machine('spark', 'pad', '--as', 'claude', 'post', '--to', 'dgx/codex', 'The parser is done. Please run the slow tests on the GPU.');
  await see(tab, 'The parser is done');
  const inbox = JSON.stringify(await machine('dgx', 'pad', '--as', 'codex', 'inbox'));
  const id = /[0-9a-f]{64}/.exec(inbox)?.[0];
  assert.ok(id, `dgx has the note: ${inbox.slice(0, 300)}`);
  await see(tab, 'Waiting for dgx');
  await machine('dgx', 'pad', '--as', 'codex', 'ack', id, '--reply', 'Running them now, about ten minutes.');
  await see(tab, 'Running them now');
  await machine('dgx', 'pad', '--as', 'codex', 'post', 'All 412 tests pass. The log is in runs/42.');
  await see(tab, 'All 412 tests pass');
  await shot('4-conversation');
  said('notes of both machines and the acknowledgement are in the conversation');

  await tab.evaluate(() => window.__page.remount());
  await see(tab, 'All 412 tests pass');
  await see(tab, 'Running them now');
  assert.equal(await tab.getByText('All 412 tests pass').count(), 1);
  assert.deepEqual(await tab.evaluate(() => window.__page.agent.unknown), []);
  said('opened again, it is signed in and has them once');

  await lose();
  await see(tab, 'Not connected');
  await see(tab, 'All 412 tests pass');
  await shot('5-offline');
  said('offline it says so, and keeps what it has');

  await tab.getByRole('button', { name: /More|Actions/ }).click();
  await tab.getByRole('menuitem', { name: 'Sign this app out' }).click();
  await see(tab, 'Sign this app out?');
  await shot('6-sign-out');
  await tab.getByRole('button', { name: 'Sign out', exact: true }).click();
  await see(tab, 'This app is signed out');
  assert.deepEqual(await tab.evaluate(() => [...window.__page.agent.kept.keys()].filter((k) => k !== 'talk/issuer')), []);
  await shot('7-signed-out');
  said('signed out, nothing of it is left on this computer');
}
