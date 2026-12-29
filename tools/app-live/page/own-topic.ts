/**
 * The app's topic for a member who is alone in it, beside the apps server's double: the kernel
 * keeps the first group claimed for a topic (`TopicGroup`), and the agent makes the group, takes
 * what is published in it and lets it go. There is nobody to deliver to.
 */
import type { AppsRequest } from 'citadel-workspace-client-ts';
import type { AppsAnswer } from '@/lib/citadel-apps/wire/apps-answer';
import { readAppsAnswer } from '@/lib/citadel-apps/wire/apps-answer';
import type { Json } from '@/lib/citadel-apps/runtime/agent-link';
import { GROUP_GONE } from '@/lib/citadel-apps/runtime/topic-admission';
import type { AppsTransport } from '@/lib/workspace-service/apps-operations';

export function ownTopic(server: AppsTransport): AppsTransport {
  const held: Map<string, string> = new Map();
  return {
    ...server,
    request: async (r: AppsRequest, isOurs: (a: AppsAnswer) => boolean): Promise<AppsAnswer> => {
      if (typeof r !== 'object' || !('TopicGroup' in r)) return server.request(r, isOurs);
      const { install_id, topic, claim, replaces } = r.TopicGroup;
      if (claim !== null && (held.get(topic) ?? null) === replaces) held.set(topic, claim);
      const a: AppsAnswer = readAppsAnswer({ TopicGroup: { install_id, topic, group_key: held.get(topic) ?? null } });
      if (!isOurs(a)) throw new Error(`the answer ${a.kind} was not taken`);
      return a;
    },
  };
}

/** The agent's answer to a group request, or null when it is not one. A group its only member left is gone. */
export function groupAnswers(): (name: string, body: Json) => Json | null {
  const joined: Map<string, unknown> = new Map();
  let made: bigint = 0n;
  return (name: string, body: Json): Json | null => {
    const { cid, request_id, group_key } = body;
    const mgid: string = String((group_key as { mgid?: bigint } | undefined)?.mgid);
    if (name === 'GroupCreateAppTopic') {
      const key = { cid, mgid: ++made };
      joined.set(String(made), key);
      return { GroupCreateSuccess: { cid, request_id, group_key: key } };
    }
    if (name === 'GroupListJoined') return { GroupListJoinedSuccess: { cid, request_id, groups: [...joined.values()] } };
    if (name === 'GroupRequestJoin') return { GroupRequestJoinFailure: { cid, request_id, message: GROUP_GONE } };
    if (name === 'GroupMessage') return { GroupMessageSuccess: { cid, request_id, group_key } };
    if (name === 'GroupLeave' && joined.delete(mgid)) return { GroupLeaveSuccess: { cid, request_id, group_key } };
    return null;
  };
}
