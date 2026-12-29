/**
 * The synchronized.work app of this checkout as a node's page, or (`?scope=self`) as a member's
 * own tab in their Scratchpad, in the shipped Citadel Workspace
 * runtime: the real worker, ports and conversation, over a live node (live-agent.ts). The module
 * and its manifest are served by run.mjs. Copied beside the workspace's own app-page harness for
 * a run, whose server double and worker probe it uses.
 */
import { createRoot, type Root } from 'react-dom/client';
import { MemoryRouter } from 'react-router-dom';
import '@/index.css';
import { paintHarnessLook } from '../harness-look';
import type { AppInstall, AppListing } from 'citadel-workspace-client-ts';
import { AppPagePane } from '@/components/office/app-zone/AppPagePane';
import { AppTabPane } from '@/components/office/app-zone/AppTabPane';
import { AppZoneContext, zoneClaims, type AppZoneEnvironment } from '@/components/office/app-zone/app-zone-environment';
import { ConfirmDialogProvider } from '@/components/shared/confirm-dialog';
import { listedApps } from '@/lib/citadel-apps/listing-model';
import { peerForMe, recordPeerConsent } from '@/lib/citadel-apps/peer-for-me';
import { pageAppNotices } from '@/lib/citadel-apps/app-notices';
import type { ConsentChoice } from '@/lib/citadel-apps/member-consent-types';
import { InstanceSlots } from '@/lib/citadel-apps/host/instance-slots';
import { STANDARD_HOST_POLICY } from '@/lib/citadel-apps/host/limits';
import { createAppZoneRuntime } from '@/lib/citadel-apps/runtime/zone-runtime';
import { OpenedFiles } from '@/lib/citadel-apps/runtime/opened-files';
import { animationFrames } from '@/lib/citadel-apps/runtime/zone-input';
import { pageZoneWatchers } from '@/lib/citadel-apps/runtime/zone-watchers';
import { pageArtifactVerifier, type AppSignatureCheck } from '@/lib/citadel-apps/runtime/verifier';
import { instanceManager } from '@/lib/multi-instance';
import { harnessServer, type HarnessServer } from '../app-page-harness/apps-server';
import { NoticeList, NoticeOpener, type NoticeProbe } from '../app-page-harness/notices';
import { watchedSpawn, type WorkerProbe } from '../app-page-harness/worker-probe';
import { liveAgent, type LiveAgent } from './live-agent';
import { ownTopic } from './own-topic';
import type { AppsTransport } from '@/lib/workspace-service/apps-operations';

// The look, as the app paints it: the default unless the URL or the run asks (lib/harness-look.ts).
paintHarnessLook();
const PERSONAL: boolean = new URLSearchParams(window.location.search).get('scope') === 'self';
const [ME, INSTALL_ID, NODE_ID, APP_ID]: string[] = ['alice', 'install-live', PERSONAL ? 'workspace-root' : 'node-live', 'work.synchronized.app'];
/** The member's workspace session (`cid` on every AppSession* request): any signed-in session's; not the server's 7000. */
const MEMBER_CID: bigint = 11n;

const hex = (b: ArrayBuffer): string => Array.from(new Uint8Array(b), (x: number) => x.toString(16).padStart(2, '0')).join('');
const sha = async (b: Uint8Array): Promise<string> => hex(await crypto.subtle.digest('SHA-256', new Uint8Array(b)));

interface PageProbe {
  agent: LiveAgent;
  worker: WorkerProbe;
  remount: () => void;
  look: (theme: 'light' | 'dark') => void;
}

function look(theme: 'light' | 'dark'): void {
  document.documentElement.classList.toggle('dark', theme === 'dark');
  paintHarnessLook();
}

async function start(): Promise<void> {
  const wasm: Uint8Array = new Uint8Array(await (await fetch('/live/app.wasm')).arrayBuffer());
  const manifestText: string = await (await fetch('/live/manifest.json')).text();
  const manifestBytes: Uint8Array = new TextEncoder().encode(manifestText);
  const manifest = JSON.parse(manifestText) as { version: string; publisher: { mldsa65_public_key: string }; capabilities: { cap: AppInstall['granted'][number]; hosts?: string[] }[] };
  const HOSTS: string[] = manifest.capabilities.flatMap((c) => c.hosts ?? []);
  const GRANTED: AppInstall['granted'] = manifest.capabilities.map((c) => c.cap).filter((c) => PERSONAL || !c.startsWith('group.topic.')); // a page's folder is shared with members who are not here
  const key: string = manifest.publisher.mldsa65_public_key;
  const [mHash, wHash] = [await sha(manifestBytes), await sha(wasm)];
  const standIn = (m: string, w: string): Promise<string> => sha(new TextEncoder().encode(`${key}|${APP_ID}|${manifest.version}|${m}|${w}`));
  const check: AppSignatureCheck = async (i) => hex(i.signature.slice().buffer) === await standIn(i.manifestSha256Hex, i.wasmSha256Hex);
  const server: HarnessServer = harnessServer({ installId: INSTALL_ID, manifestBytes, signatureHex: await standIn(mHash, wHash), wasm });
  const transport: AppsTransport = ownTopic(server.transport);
  const agent: LiveAgent = liveAgent();
  const listing: AppListing = { source: { Global: { catalogue_version: 1n } }, manifest_bytes: manifestBytes, signature: await standIn(mHash, wHash) };
  const install: AppInstall = {
    id: INSTALL_ID, app_id: APP_ID, version: manifest.version, manifest_sha256: mHash, artifact_sha256: wHash, pinned_publisher_key: key,
    scope: PERSONAL ? { SelfOnly: ME } : { Node: NODE_ID }, granted: GRANTED,
    details: { host_network_hosts: HOSTS, server_network_hosts: [], ihttp_routes: [], ihttp_call_targets: [], ihttp_p2p_routes: [], topics: PERSONAL ? ['notes'] : [] },
    installed_by: ME, installed_at_ms: 1n, state: 'Active', previous: null, injected_header_into: [], source: { Global: { catalogue_version: 1n } },
  };
  const worker: WorkerProbe = { pendingEvents: 0, eventsDone: 0, notifyCalls: 0, frames: 0, fromWorker: {}, contexts: [] };
  // This tab acts as the member's session, as a sign-in sets it (getCurrentCid reads it first).
  instanceManager.setCid(MEMBER_CID);
  const verifier = pageArtifactVerifier(crypto.subtle, check);
  const runtime = createAppZoneRuntime({
    transport, verifier, policy: STANDARD_HOST_POLICY, slots: new InstanceSlots(8),
    clock: { now: () => performance.now(), after: (ms: number, fire: () => void) => { const id: number = window.setTimeout(fire, ms); return () => window.clearTimeout(id); } },
    spawn: watchedSpawn(worker), frames: animationFrames, watch: pageZoneWatchers, newInstanceId: () => crypto.randomUUID(),
    audit: (): void => undefined, report: (what: string, detail: unknown): void => console.error(what, detail),
    offscreen: (c: HTMLCanvasElement) => c.transferControlToOffscreen(),
    portWorld: async () => ({
      transport, agent: agent.link, agentSession: { cid: MEMBER_CID },
      log: { LogWrite: ({ level, message }) => { console.info(`[app ${level}] ${message}`); return { ok: null }; } },
      pushes: () => () => undefined, sha256Hex: verifier.sha256Hex, nowMs: () => Date.now(), every: () => () => undefined,
      // Nobody else is on this page's peer plane.
      peerCid: () => null, presence: () => null, peerForMe, topicRecord: { group: () => undefined, request: () => undefined },
      // One tab: no other tab's leave to keep this page's groups from.
      groupHolds: { held: () => undefined, released: () => undefined },
      report: (what: string, detail: unknown): void => console.warn(what, detail), notices: pageAppNotices,
      // A worker app hears no storage changes, so there is nobody to announce its own-store writes to.
      ownWrites: null,
    }),
    pageUrl: () => window.location.href, locale: () => 'en', dpr: () => window.devicePixelRatio, theme: () => ({}),
    opened: new OpenedFiles(),
  });
  const env: AppZoneEnvironment = {
    nodeId: NODE_ID, me: ME, ancestors: [], mayInstall: 'yes', managesApps: 'no', runtime,
    data: { listing: async () => ({ ok: true, value: listedApps([listing])[0] }), installs: async () => ({ ok: true, value: [install] }), setDisabledForMe: async (_i: string, d: boolean) => ({ ok: true, value: d }),
      surfaceChoices: async () => ({ ok: true, value: new Map() }), setPeerConsentForMe: async (i: string, c: ConsentChoice) => { const consent = { ...c, at_ms: 1n }; recordPeerConsent(i, consent); return { ok: true, value: consent }; }, uninstall: async () => ({ ok: false, refusal: 'Unavailable' }),
      install: async () => { throw new Error('the harness installs nothing'); } },
    // Nothing here presses "Try again": the data never fails to load.
    reload: (): void => undefined,
    openLink: () => undefined, linkUrl: () => '', copyText: async () => undefined, ...zoneClaims(),
  };

  const notices: NoticeProbe = { entries: [], location: '' };
  const probe: PageProbe = { agent, worker, remount: () => undefined, look };
  (window as unknown as { __page: PageProbe }).__page = probe;

  const root: HTMLElement | null = document.getElementById('root');
  if (root === null) throw new Error('the harness page has no #root');
  const page: Root = createRoot(root);
  const render = (mounted: boolean): void => page.render(
    <MemoryRouter initialEntries={['/workspace']}>
      <ConfirmDialogProvider>
        <NoticeOpener probe={notices} />
        {/* Styled inline: Tailwind generates only the classes it finds under src/. The pane a node page fills (AppNodePage). */}
        <div data-testid="harness-node-pane" className="flex w-full flex-col overflow-hidden bg-background" style={{ height: '100dvh' }}>
          {mounted ? <AppZoneContext.Provider value={env}>{PERSONAL ? <AppTabPane appId={APP_ID} tabId="live" /> : <AppPagePane page={{ app: APP_ID, installId: INSTALL_ID }} />}</AppZoneContext.Provider> : null}
        </div>
        <NoticeList cid={MEMBER_CID.toString()} probe={notices} />
      </ConfirmDialogProvider>
    </MemoryRouter>,
  );
  probe.remount = (): void => {
    render(false);
    // The next frame, as a reloaded page mounts its pane anew.
    requestAnimationFrame((): void => render(true));
  };
  render(true);
}

void start();
