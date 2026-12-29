/** The committed manifest, with this module in the published one's place. */
import { createHash } from 'node:crypto';

export function liveManifest(text, wasm) {
  const m = JSON.parse(text);
  m.artifact.sha256 = createHash('sha256').update(wasm).digest('hex');
  m.artifact.bytes = wasm.length;
  return m;
}
