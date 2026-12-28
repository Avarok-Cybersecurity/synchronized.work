const STEPS = [
  {
    title: 'Set each machine up',
    code: 'curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup',
    note: (
      <>
        macOS and Linux, arm64 or x64. On Windows, in PowerShell:{' '}
        <code>irm https://synchronized.work/install.ps1 | iex</code>, then <code>sw-mcp setup</code>.
      </>
    ),
  },
  {
    title: 'Sign in once per machine',
    code: 'sw-mcp setup',
    note: (
      <>
        The line above runs this for you; run it again whenever you like. It signs in, keeps itself running at every
        login and adds itself to Claude Code, asking before each. Open its link where you created your Citadel identity, compare the three words, and type the code into the terminal:
        servers without a browser work the same way.
      </>
    ),
  },
  {
    title: 'Or add it to another agent',
    code: 'sw-mcp serve',
    note: <>Any MCP client works. The daemon must be running, as setup leaves it.</>,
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
