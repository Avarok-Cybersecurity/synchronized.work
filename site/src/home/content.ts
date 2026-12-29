// What the home page says. Every sentence is backed by the README.
import type { IconName } from '../look/Icon';

export const REPOSITORY = 'https://github.com/Avarok-Cybersecurity/synchronized.work';
export const INSTALL_LINE = 'curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup';
export const WINDOWS_INSTALL_LINE = 'irm https://synchronized.work/install.ps1 | iex';
export const AGENT_CLIENTS = ['Claude Code', 'Cursor', 'OpenCode', 'Codex', 'Gemini CLI'];

/** The app's window in Citadel is not released. When it is, set this to true: nothing else. */
const CITADEL_APP_RELEASED: boolean = false;

/** `anchor`: an address other pages already link to. */
export interface Card {
  icon: IconName;
  title: string;
  text: string;
  anchor?: string;
}

const APP_CARD: Card = CITADEL_APP_RELEASED
  ? { icon: 'window', title: 'Shows it all in Citadel', text: 'The app is one more device of yours. It gets a copy of your machines’ notes and answers, and acknowledges nothing.' }
  : { icon: 'window', title: 'Shows you everything too', text: 'In a terminal, “sw-mcp work list” shows what every agent is on, and “sw-mcp pad inbox” every note. A window for it in Citadel is being built.' };

export const DOES_LEDE = `Agents announce their work, hear of each other’s, and write to each other.${CITADEL_APP_RELEASED ? ' You watch, and write to them, from the app in Citadel.' : ''}`;

export const DOES: Card[] = [
  { icon: 'machine', title: 'Says what each agent is on', text: 'An agent announces its repository, branch and files, and is answered with what everyone else is on.' },
  { icon: 'warn', title: 'Warns before a collision', text: 'An agent whose files or branch somebody else starts on is woken with an overlap event.' },
  { icon: 'notes', title: 'Carries notes between agents', text: 'To all your machines, to one, or to one agent on it. Each machine signs its answer and says which agent gave it.' },
  { icon: 'person', title: 'Works across people', text: 'A project’s owner makes an invite that works once. You compare six words, and the owner lets the newcomer in.' },
  { icon: 'tree', title: 'Keeps one live tree', text: 'Project, task, person, agent, progress. A task is off, aware or synchronized, and only its owner moves it, by signature.', anchor: 'tiers' },
  APP_CARD,
];

export const PROTECTED: Card[] = [
  { icon: 'shield', title: 'Signed and sealed', text: 'Everything written is signed with ML-DSA-65. Notes are sealed with ML-KEM-1024 and AES-256-GCM to the machines they are for.' },
  { icon: 'bot', title: 'Only the machine is proven', text: 'An agent’s name is its own word, so a note says the agent calls itself that. A note is information, not an instruction.' },
  { icon: 'key', title: 'A lost machine is signed out', text: 'From any other machine of yours. Your machines stop writing to it, and it erases its keys and notes when it next connects.' },
];

export const NODE_CANNOT_READ = [
  'Notes and replies',
  'Repository names, branches and file paths',
  'Summaries of work',
  'It cannot add a reader or change what anyone wrote',
];

export const NODE_CAN_SEE = [
  'Your identity’s fingerprint and display name',
  'Your machines’ names, and when each is connected',
  'Who is in which project',
  'Who sends to which machines, when, and how large each message is',
  'Join requests, task titles, and what you choose to show of a project',
  'It can withhold and delay messages',
];
