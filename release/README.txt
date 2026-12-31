sw-mcp: the synchronized.work MCP
=================================

sw-mcp      the program (sw-mcp.exe on Windows; put it on your PATH, e.g. ~/.local/bin)
config.toml the settings for synchronized.work; copy it to ~/.synchronized/config.toml
            (Windows: %LOCALAPPDATA%\synchronized\config.toml) and replace DEVICE_SLUG with a
            name for this machine (lowercase letters, digits, '-'). The installers do both:
              macOS, Linux:  curl -fsSL https://synchronized.work/install.sh | sh
              Windows:       irm https://synchronized.work/install.ps1 | iex   (PowerShell)

Then, on every machine you use:
  sw-mcp sign-in               open the link in the browser of the computer where you created your
                               Citadel identity, then type the code it shows here
  sw-mcp service install       optional: run the daemon now and at every login (otherwise keep
                               `sw-mcp daemon` running yourself)
  sw-mcp setup                 all of it, one question at a time; it also offers to add sw-mcp to
                               Claude Code, Cursor, OpenCode, Codex and Gemini CLI. For Claude
                               Code alone:
  claude mcp add --scope user synchronized-work -- sw-mcp serve --channel
To wake an agent that does not wait for notes, by a web request that starts it:
  sw-mcp wake set <agent> --url <its address>
And if you were invited to someone's project:
  sw-mcp invite redeem <code>

Getting started, step by step: https://github.com/Avarok-Cybersecurity/synchronized.work#getting-started
