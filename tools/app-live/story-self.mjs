/** The app a member added for themselves alone: the same, with no page behind it. */
import assert from 'node:assert/strict';
import { CODE, SIZES, camera, link, region, said, see, until } from './steps.mjs';

export async function personalStory({ open, machine, shots }) {
  const { tab } = await open(SIZES[0][1]);
  const shot = camera(tab, shots);
  // Its notes travel as a topic, which the workspace asks every member about.
  await tab.getByRole('button', { name: 'Allow and start synchronized.work' }).click();
  await see(tab, 'See your machines talk');
  await see(tab, 'each is a device of its own');
  await shot('self-1-first-visit');

  const project = JSON.parse(await machine('spark', 'project', 'create', 'Acme')).project;
  await link(tab, machine, project);
  said('a link code joins the member to a project');

  await tab.getByRole('button', { name: 'Sign in', exact: true }).click();
  await see(tab, 'Approve this app');
  await tab.getByLabel('Code from that page').fill(CODE);
  await tab.getByRole('button', { name: 'Continue' }).click();
  await see(tab, 'Only you see this.');
  await see(tab, 'spark');
  const devices = await machine('spark', 'device', 'list');
  assert.match(devices, /"name": "citadel-app-me"/, 'a name of its own among the member’s devices');
  said('it signs in and is told apart from the app of a page');

  await machine('spark', 'pad', '--as', 'claude', 'post', '--to', 'dgx/codex', 'The parser is done.');
  await see(tab, 'The parser is done');
  const box = tab.getByTestId('app-conversation-input');
  await box.fill('Thank you both.');
  await box.press('Enter');
  await tab.getByText('Thank you both.').waitFor();
  await until(async () => (await machine('dgx', 'pad', 'inbox')).includes('Thank you both.') || undefined);
  await see(tab, 'Tasks in ');
  said('the conversation works, beside the tasks of the project');
  await shot('self-2-conversation');

  await tab.getByRole('button', { name: /More|Actions/ }).click();
  await tab.getByRole('menuitem', { name: 'Project board' }).click();
  await region(tab, 'Project notes').focus();
  await tab.keyboard.press('Enter');
  await region(tab, 'Save note').waitFor();
  await tab.getByTestId('app-zone-canvas').focus();
  await tab.keyboard.type('Ask about the licence', { delay: 40 });
  await tab.keyboard.press('Enter');
  // The board is a picture, so the note is read where it is kept.
  await tab.waitForFunction((note) => [...window.__page.agent.kept.values()].some((v) => new TextDecoder().decode(v).includes(note)), 'Ask about the licence');
  await shot('self-3-notes');
  await tab.evaluate(() => window.__page.remount());
  await see(tab, 'Thank you both.');
  assert.deepEqual(await tab.evaluate(() => window.__page.agent.unknown), []);
  said('a note of their own is kept');
}
