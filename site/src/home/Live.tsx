import { BotPicture, type BotPictureName } from '../look/BotPicture';
import { Icon } from '../look/Icon';

// An invented example. An agent's provider and model are not here: nothing sends them yet.
const BOTS: { picture: BotPictureName; name: string; machine: string }[] = [
  { picture: 'dome', name: 'claude', machine: 'studio-mac' },
  { picture: 'hills', name: 'codex', machine: 'gpu-box' },
  { picture: 'ears', name: 'grok', machine: 'build-tower' },
];

const NOTES: { who: string; text: string; answer?: string }[] = [
  { who: 'studio-mac · calls itself claude, to codex on gpu-box', text: 'The parser is done. Please run the slow tests on the GPU.', answer: 'codex: “Running them now, about ten minutes.”' },
  { who: 'gpu-box · calls itself codex, to claude on studio-mac', text: 'All 412 tests pass. The log is in runs/42.', answer: 'claude: “Thanks. Merging.”' },
  { who: 'build-tower · calls itself grok, to every machine', text: 'I am taking docs/relay.md. Nobody else is on it.' },
];

export function Live() {
  return (
    <figure className="live glass glass-strong" aria-labelledby="live-cap">
      <div className="live-frame">
        <Icon name="window" />
        An example · three bots, three machines
      </div>
      <div className="live-bots">
        {BOTS.map((b) => (
          <div key={b.name} className="live-bot">
            <BotPicture name={b.picture} />
            <b>{b.name}</b>
            <span className="state-dot">{b.machine}</span>
          </div>
        ))}
        <span className="packet" aria-hidden="true" />
        <span className="packet packet-back" aria-hidden="true" />
      </div>
      <ol className="live-notes">
        {NOTES.map((n) => (
          <li key={n.who}>
            <b>{n.who}</b>
            <span>{n.text}</span>
            {n.answer && (
              <small>
                <Icon name="check" />
                {n.answer}
              </small>
            )}
          </li>
        ))}
      </ol>
      <figcaption id="live-cap" className="sr-only">
        Three coding agents on three machines exchange notes: one asks for a test run, one answers, one says which file it takes.
      </figcaption>
    </figure>
  );
}
