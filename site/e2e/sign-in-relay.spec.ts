import { expect, test } from '@playwright/test';

// `POST /sign-in/complete` (crates/sw-worker/src/relay.rs) in the real Worker, up to the point where
// it would ask work.avarok.net: every request here is refused before that. What is forwarded and
// which answers come back is relay_tests.rs's.
const COMPLETION = {
  v: 2, client: 'synchronized.work', code: 'ZTBN-PG9A',
  verifier: 'M5KIIDSMpWihPSDi-F8rzj4tGCdAedQ1MiJSu-ytIy8',
  device: 'citadel-app#lo3-DPqjiOqiG7LBLzafCLu0_FaUUCCVp21nsDEOibY',
};
const PER_MINUTE = 10;

test('only a version 2 completion of this service is asked of the issuer, a few a minute', async ({ request }, info) => {
  test.skip(info.project.name !== 'desktop', 'one address, one limit: a second project would share it');
  const send = (data: unknown, type = 'application/json') => request.post('/sign-in/complete', { data: typeof data === 'string' ? data : JSON.stringify(data), headers: { 'content-type': type } });
  const answers: [string, number][] = [];
  for (const [why, response] of [
    ['version 1', await send({ ...COMPLETION, v: 1 })],
    ['another client', await send({ ...COMPLETION, client: 'sw-mcp' })],
    ['another member', await send({ ...COMPLETION, password: 'x' })],
    ['too long', await send({ ...COMPLETION, code: 'Z'.repeat(4096) })],
    ['no JSON', await send(COMPLETION, 'text/plain')],
  ] as const) {
    answers.push([why, response.status()]);
    expect(response.headers()['cache-control'], why).toBe('no-store');
    expect(typeof ((await response.json()) as { error: unknown }).error, why).toBe('string');
  }
  expect(answers).toEqual([['version 1', 400], ['another client', 400], ['another member', 400], ['too long', 413], ['no JSON', 415]]);
  const more: number[] = [];
  for (let i = answers.length; i <= PER_MINUTE; i++) more.push((await send({ ...COMPLETION, v: 1 })).status());
  expect(more.at(-1)).toBe(429);
});
