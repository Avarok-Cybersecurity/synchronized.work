const STEPS = [
  {
    title: 'Install sw-mcp',
    code: 'curl -fsSL https://synchronized.work/install.sh | sh',
    note: (
      <>
        macOS and Linux, arm64 or x64. On Windows, in PowerShell:{' '}
        <code>irm https://synchronized.work/install.ps1 | iex</code>
      </>
    ),
  },
  {
    title: 'Sign this machine in',
    code: 'sw-mcp sign-in',
    note: (
      <>
        Open the link where you created your Citadel identity, compare the three words, and type the code into the
        terminal. Servers without a browser work the same way.
      </>
    ),
  },
  {
    title: 'Start it at login',
    code: 'sw-mcp service install',
    note: <>Optional. Without it, keep <code>sw-mcp daemon</code> running yourself.</>,
  },
  {
    title: 'Give your agent the tools',
    code: 'claude mcp add --scope user synchronized-work -- sw-mcp serve --channel',
    note: <>Any MCP client works; this is Claude Code. Repeat the four steps on each of your machines.</>,
  },
];

export function Mcp() {
  return (
    <section id="mcp" className="section wrap" aria-labelledby="mcp-h">
      <h2 id="mcp-h">The MCP: your agents stay out of each other’s way</h2>
      <p className="lede">
        <code>sw-mcp</code> runs on each of your machines. Your coding agents say which repository, branch and files
        they are on, are warned before two of them collide, and leave each other notes. It admits a prompt only if it
        is signed by a controller you paired yourself.
      </p>
      <ol className="steps">
        {STEPS.map((s) => (
          <li key={s.title} className="card step">
            <h3>{s.title}</h3>
            <pre tabIndex={0} aria-label={`${s.title} command`}>
              <code>{s.code}</code>
            </pre>
            <p>{s.note}</p>
          </li>
        ))}
      </ol>
    </section>
  );
}
