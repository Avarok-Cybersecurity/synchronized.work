/**
 * The member's Citadel agent as the page reaches it (AgentLink), joined to `sw-devnode app`:
 * sessions and requests over `net.host` go out through `__toAgent` and come back through
 * `__fromAgent` (run.mjs binds both). `storage.local` is a map here, which outlives a reopened
 * page as the agent's store does.
 */
import type { AgentLink, Json } from '@/lib/citadel-apps/runtime/agent-link';
import { groupAnswers } from './own-topic';

type Line = Record<string, unknown>;
export interface LiveAgent {
  readonly link: AgentLink;
  readonly kept: ReadonlyMap<string, Uint8Array>;
  readonly unknown: string[];
}
interface Bridge { __toAgent: (line: Line) => Promise<void>; __fromAgent: (line: Line) => void; __early?: Line[] }

const view = (v: unknown): Uint8Array => (ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : new Uint8Array());
const encode = (v: unknown): string => btoa(Array.from(view(v), (b: number) => String.fromCharCode(b)).join('')).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
const decode = (s: string): Uint8Array => Uint8Array.from(atob(s.replaceAll('-', '+').replaceAll('_', '/')), (c: string) => c.charCodeAt(0));

export function liveAgent(): LiveAgent {
  const bridge: Bridge = window as unknown as Bridge;
  const listeners: Set<(m: unknown) => void> = new Set();
  const kept: Map<string, Uint8Array> = new Map();
  const unknown: string[] = [];
  const asked: Map<number, Json> = new Map();
  let open: Json | null = null;
  let state: Line | null = null;
  let next: number = 0;
  const emit = (m: Json): void => { setTimeout((): void => { for (const l of [...listeners]) l(m); }, 0); };

  let waiting: unknown = undefined;
  const tellState = (request_id: unknown): void => {
    if (open === null) return;
    if (state === null) { waiting = request_id; return; } // answered with the first state
    const now: unknown = state.state === 'closed' ? { closed: { reason: state.reason } } : state.state;
    emit({ AppSessionState: { cid: open.cid, request_id, install_id: open.install_id, session: 1, server_cid: BigInt(String(state.cid ?? 0)), state: now } });
  };
  bridge.__fromAgent = (line: Line): void => {
    if ('state' in line) {
      state = { cid: state?.cid, ...line };
      tellState(waiting);
      waiting = undefined;
    } else if ('message' in line && open !== null) {
      emit({ AppSessionMessage: { cid: open.cid, request_id: undefined, install_id: open.install_id, session: 1, body: decode(String(line.message)) } });
    } else if ('fetched' in line) {
      const f = line.fetched as { id: number; status?: number; body: string };
      const a: Json | undefined = asked.get(f.id);
      if (a !== undefined && f.status === undefined) emit({ AppFetchFailure: { cid: a.cid, request_id: a.request_id, refusal: { kind: 'Policy' } } });
      else if (a !== undefined) emit({ AppFetchResponse: { cid: a.cid, request_id: a.request_id, status: f.status, headers: [], body: decode(f.body) } });
    }
  };

  for (const line of bridge.__early ?? []) bridge.__fromAgent(line);

  const groupAnswer = groupAnswers();
  const kv = (body: Json): void => {
    const op = body.op as Record<string, { key: string; value?: unknown; prefix?: string }>;
    const answer = (result: unknown): void => emit({ AppKvResponse: { cid: body.cid, request_id: body.request_id, result } });
    if (op.Get !== undefined) return answer({ Value: kept.get(op.Get.key) });
    if (op.List !== undefined) return answer({ Keys: { keys: [...kept.keys()].filter((k) => k.startsWith(String(op.List.prefix))).sort(), next: undefined } });
    if (op.Set !== undefined) kept.set(op.Set.key, view(op.Set.value).slice());
    else if (op.Delete !== undefined) kept.delete(op.Delete.key);
    else unknown.push(JSON.stringify(Object.keys(op)));
    answer('Done');
  };
  const send = async (request: Record<string, unknown>): Promise<void> => {
    const name: string = Object.keys(request)[0] ?? '';
    const body: Json = request[name] as Json;
    if (name === 'AppSessionOpen') {
      open = body;
      tellState(body.request_id);
    } else if (name === 'AppSessionSend') await bridge.__toAgent({ send: encode(body.body) });
    else if (name === 'AppKv') kv(body);
    else if (name === 'AppFetch') {
      const r = body.request as { method: string; url: string; body: unknown };
      asked.set(++next, body);
      await bridge.__toAgent({ fetch: { id: next, method: r.method, url: r.url, body: encode(r.body) } });
    } else {
      const group: Json | null = groupAnswer(name, body);
      if (group !== null) emit(group);
      else if (name !== 'AppSessionClose') unknown.push(name);
    }
  };
  return {
    kept, unknown,
    link: {
      send,
      listen: (h: (m: unknown) => void): (() => void) => { listeners.add(h); return (): void => { listeners.delete(h); }; },
      newRequestId: (): string => crypto.randomUUID(),
    },
  };
}
