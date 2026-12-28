/** The published manifest with what the conversation asks for, and this build's artifact. */
import { createHash } from 'node:crypto';

const ASKS = [
  { cap: 'group.topic.subscribe', why: 'Shows the notes others write in the project', optional: true, topics: ['notes'] },
  { cap: 'group.topic.publish', why: 'Shares the notes you write in the project', optional: true, topics: ['notes'] },
  { cap: 'ui.conversation', why: 'Shows what your machines write to each other', optional: true },
  { cap: 'storage.local', why: 'Keeps the app\'s keys and the notes it was sent on this computer', optional: true },
  { cap: 'random', why: 'Makes the keys and seals what you write', optional: true },
  { cap: 'clock', why: 'Dates what you write and says when a note came', optional: true },
];

export function liveManifest(text, wasm) {
  const m = JSON.parse(text);
  const held = new Set(m.capabilities.map((c) => c.cap));
  m.capabilities.push(...ASKS.filter((a) => !held.has(a.cap)));
  m.capabilities.find((c) => c.cap === 'net.host').hosts = ['synchronized.work', 'work.avarok.net'];
  m.limits.topics ??= { max_msg_bytes: 16384, max_msgs_per_s: 4 };
  m.limits.session.max_msg_bytes = 262144;
  m.artifact.sha256 = createHash('sha256').update(wasm).digest('hex');
  m.artifact.bytes = wasm.length;
  return JSON.stringify(m);
}
