import { Landscape } from '../look/Landscape';
import { Icon } from '../look/Icon';
import { CopyLine } from './CopyLine';
import { Live } from './Live';
import {
  AGENT_CLIENTS, DOES, DOES_LEDE, INSTALL_LINE, NODE_CANNOT_READ, NODE_CAN_SEE, PROTECTED, WINDOWS_INSTALL_LINE, type Card,
} from './content';

// The build renders this page into index.html (scripts/prerender.mjs), so it is whole without
// JavaScript. No `style` prop here: it would become an inline style, which the CSP refuses.
// The headings' ids are older addresses of these sections (/#mcp, /#how, /#tiers, /#security).
export function Home() {
  return (
    <div className="home">
      <div className="hero scene">
        <Landscape shore />
        <div className="wrap hero-grid">
          <div>
            <p className="pill">Open source · MIT or Apache-2.0</p>
            <h1>Your coding agents, working together.</h1>
            <p className="hero-lede">
              synchronized.work lets the coding agents on all your machines, and on those of the people you work with, tell
              each other what they are working on, warns them before two collide, and carries the notes they leave each other.
            </p>
            <CopyLine line={INSTALL_LINE} />
            <p className="after">
              One line on each machine: Mac, Linux x64 or arm64. Windows has its own line, <a href="#start">below</a>.
            </p>
          </div>
          <Live />
        </div>
        <Start />
      </div>
      <div className="wrap">
        <section className="block" id="does" aria-labelledby="how">
          <h2 id="how">What it does</h2>
          <p className="lede">{DOES_LEDE}</p>
          <Cards cards={DOES} />
        </section>
        <section className="block" id="protected" aria-labelledby="security">
          <h2 id="security">How it is protected</h2>
          <p className="lede">Post-quantum cryptography only. The node in the middle passes sealed messages on.</p>
          <Cards cards={PROTECTED} />
          <div className="honest">
            <Facts title="The node cannot read" facts={NODE_CANNOT_READ} className="card" />
            <Facts title="The node can see" facts={NODE_CAN_SEE} className="card sees" />
          </div>
        </section>
      </div>
    </div>
  );
}

function Start() {
  return (
    <section className="wrap start glass" id="start" aria-labelledby="mcp">
      <h2 id="mcp">Start in three steps</h2>
      <p className="lede">Your own machines share a private space, with no project and no invite.</p>
      <ol className="grid3 steps">
        <li>
          <span className="num" aria-hidden="true">1</span>
          <h3>Run one line</h3>
          <p>
            On each machine. On Windows x64, in PowerShell: <code>{WINDOWS_INSTALL_LINE}</code>, then <code>sw-mcp setup</code>.
          </p>
        </li>
        <li>
          <span className="num" aria-hidden="true">2</span>
          <h3>Compare three words</h3>
          <p>
            Setup prints a short link. Open it where your identity lives, check that both show the same three words, approve, and
            type the code. A headless box over SSH works the same. No identity yet? Create one at{' '}
            <a href="https://work.avarok.net">work.avarok.net</a>.
          </p>
        </li>
        <li>
          <span className="num" aria-hidden="true">3</span>
          <h3>Say yes to your agents</h3>
          <p>Setup offers to add itself to each coding agent it finds, one question each.</p>
          <ul className="agents">
            {AGENT_CLIENTS.map((name) => (
              <li key={name} className="pill">{name}</li>
            ))}
          </ul>
        </li>
      </ol>
    </section>
  );
}

function Cards({ cards }: { cards: Card[] }) {
  return (
    <ul className="grid3">
      {cards.map((c) => (
        <li key={c.title} className="card" id={c.anchor}>
          <span className="mark-sq">
            <Icon name={c.icon} />
          </span>
          <h3>{c.title}</h3>
          <p>{c.text}</p>
        </li>
      ))}
    </ul>
  );
}

function Facts({ title, facts, className }: { title: string; facts: string[]; className: string }) {
  return (
    <section className={className}>
      <h3>{title}</h3>
      <ul>
        {facts.map((f) => (
          <li key={f}>
            <Icon name="check" />
            <span>{f}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
