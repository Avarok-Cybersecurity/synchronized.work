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
/** The notes in what `pad inbox` prints. */
const notes = (inbox) => {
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
const until = async (ask) => {
  for (let left = 60; ; left--) {
    const answer = await ask();
    if (answer !== undefined) return answer;
    if (left === 0) throw new Error('no answer in 30 s');
    await new Promise((f) => setTimeout(f, 500));
  }
};
const see = (tab, words) => tab.getByText(words, { exact: false }).first().waitFor({ timeout: 30_000 });

/** A control the app drew on its board. */
const region = (tab, name) => tab.getByTestId('app-region-overlay').getByRole('button', { name, exact: true });

export async function story({ open, machine, codingAgent, shots }) {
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

  const project = JSON.parse(await machine('spark', 'project', 'create', 'Acme')).project;
  const { code } = JSON.parse(await machine('spark', 'link-code', '--project', project));
  await tab.getByRole('button', { name: 'Project board' }).click();
  await region(tab, 'Link').waitFor();
  await tab.getByTestId('app-zone-canvas').focus();
  await tab.keyboard.type(code, { delay: 60 });
  await tab.keyboard.press('Enter');
  await region(tab, 'Link').waitFor({ state: 'detached' });
  await region(tab, 'Your machines').focus();
  await tab.keyboard.press('Enter');
  said('a link code joins the page to a project');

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
  const id = notes(await machine('dgx', 'pad', '--as', 'codex', 'inbox'))[0].note_id;
  await see(tab, 'Waiting for dgx');
  await machine('dgx', 'pad', '--as', 'codex', 'ack', id, '--reply', 'Running them now, about ten minutes.');
  await see(tab, 'Running them now');
  await machine('dgx', 'pad', '--as', 'codex', 'post', 'All 412 tests pass. The log is in runs/42.');
  await see(tab, 'All 412 tests pass');
  await shot('4-conversation');
  said('notes of both machines and the acknowledgement are in the conversation');

  await tab.getByRole('button', { name: /Every machine/ }).last().click();
  await tab.getByRole('menuitemcheckbox', { name: /dgx/ }).click();
  await tab.keyboard.press('Escape');
  const box = tab.getByTestId('app-conversation-input');
  await box.fill('Stop after this run, I need the GPU.');
  await box.press('Enter');
  await see(tab, 'Waiting for dgx');
  const mine = tab.getByText('Stop after this run');
  await mine.waitFor();
  assert.equal(await box.inputValue(), '');
  const told = await machine('dgx', 'pad', 'inbox');
  assert.ok(told.includes('Stop after this run'), told.slice(0, 400));
  assert.ok(!(await machine('spark', 'pad', 'inbox')).includes('Stop after this run'), 'spark was not chosen');
  const note = notes(told).find((n) => JSON.stringify(n).includes('Stop after this run'));
  await machine('dgx', 'pad', '--as', 'codex', 'ack', note.note_id, '--reply', 'Stopping when it is done.');
  await see(tab, 'Stopping when it is done.');
  await machine('dgx', 'work', 'announce', '--agent', 'codex', '--minutes', '30', '--summary', 'Running the slow tests', 'package.json');
  await see(tab, 'Running the slow tests');
  await shot('5-written');
  said('a note written here reached the chosen machine only, its answer is shown, and what that machine works on');

  await see(tab, 'Tasks in ');
  await see(tab, 'No open task.');
  // One machine shows its checkout as a task; an agent on the other attaches to that task.
  await machine('spark', 'project', 'show', project, '--as', 'The parser', '--board', 'Acme', '--yes');
  await see(tab, 'Tasks in Acme: 1');
  await machine('spark', 'work', 'announce', '--agent', 'claude', '--minutes', '30', '--summary', 'Error messages', 'package.json');
  await machine('spark', 'work', 'progress', '--agent', 'claude', '--done', '3', '--total', '7');
  const codex = await codingAgent('dgx');
  await codex('attach', { project, task: project });
  const task = await until(async () => Object.entries((await codex('project_status', { project }))?.tasks ?? {}).find(([, t]) => t.title === 'The parser')?.[0]);
  await codex('attach', { project, task });
  await codex('post_progress', { line: 'The slow tests run on the GPU' });
  await see(tab, /3 of 7 done \(42%\)/);
  await see(tab, /^last active /);
  await see(tab, 'The slow tests run on the GPU');
  assert.equal(await tab.getByText(/UTC/).count(), 0, 'a time is the browser’s');
  await shot('5b-tasks');
  await machine('spark', 'work', 'progress', '--agent', 'claude', '--done', '7', '--total', '7');
  await see(tab, /7 of 7 done \(100%\)/);
  assert.equal(await tab.getByText(/3 of 7 done/).count(), 0);
  said('linked to a project, a machine’s task, how far it is and what the agent of the other says of it are beside the notes');

  await tab.evaluate(() => window.__page.remount());
  await see(tab, 'All 412 tests pass');
  await see(tab, 'Running them now');
  assert.equal(await tab.getByText('All 412 tests pass').count(), 1);
  assert.deepEqual(await tab.evaluate(() => window.__page.agent.unknown), []);
  said('opened again, it is signed in and has them once');

  await lose();
  await see(tab, 'Not connected');
  await see(tab, 'All 412 tests pass');
  await shot('6-offline');
  said('offline it says so, and keeps what it has');

  await tab.getByRole('button', { name: /More|Actions/ }).click();
  await tab.getByRole('menuitem', { name: 'Sign this app out' }).click();
  await see(tab, 'Sign this app out?');
  await shot('7-sign-out');
  await tab.getByRole('button', { name: 'Sign out', exact: true }).click();
  await see(tab, 'This app is signed out');
  assert.deepEqual(await tab.evaluate(() => [...window.__page.agent.kept.keys()].filter((k) => k !== 'talk/issuer')), []);
  await shot('8-signed-out');
  said('signed out, nothing of it is left on this computer');
}
