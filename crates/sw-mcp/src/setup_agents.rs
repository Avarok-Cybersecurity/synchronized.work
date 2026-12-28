//! The coding agents `sw-mcp setup` can add this server to (pure): what each is called, and the
//! command of its own that adds a server, or the file it reads where it has none. Checked
//! against each one's documentation and, but for Cursor, against the program itself (2026-12).

use serde_json::json;

use crate::setup::MCP_NAME;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    Cursor,
    OpenCode,
    Codex,
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// This agent is not on this machine.
    Missing,
    Added,
    NotAdded,
    /// It is, but its settings cannot be read: why.
    Unclear(String),
}

/// Where an agent's settings name its servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Under the home directory; the first that exists counts.
    pub files: &'static [&'static str],
    pub section: &'static str,
}

impl Agent {
    pub const ALL: [Self; 5] = [
        Self::ClaudeCode,
        Self::Cursor,
        Self::OpenCode,
        Self::Codex,
        Self::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Cursor => "Cursor",
            Self::OpenCode => "OpenCode",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini CLI",
        }
    }

    pub fn program(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Cursor => "cursor",
            Self::OpenCode => "opencode",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }

    /// Claude Code alone is shown a note as it arrives (`serve --channel`).
    pub fn is_pushed_to(self) -> bool {
        self == Self::ClaudeCode
    }

    /// What starts the server for this agent, `program` being this binary and its `--home`.
    pub fn server(self, program: &[String]) -> Vec<String> {
        let mut all = program.to_vec();
        all.push("serve".into());
        if self.is_pushed_to() {
            all.push("--channel".into());
        }
        all
    }

    /// The arguments of the agent's own command that adds `server`; `None`: it has none.
    pub fn add_args(self, server: &[String]) -> Option<Vec<String>> {
        let (program, args) = server.split_first()?;
        let mut all: Vec<&str> = match self {
            Self::Cursor => return None,
            Self::ClaudeCode => vec!["mcp", "add", "--scope", "user", MCP_NAME, "--", program],
            Self::OpenCode | Self::Codex => vec!["mcp", "add", MCP_NAME, "--", program],
            // Its `--` comes after the program: what follows are the server's arguments.
            Self::Gemini => vec!["mcp", "add", "--scope", "user", MCP_NAME, program, "--"],
        };
        all.extend(args.iter().map(String::as_str));
        Some(all.into_iter().map(str::to_owned).collect())
    }

    pub fn has_command(self) -> bool {
        self != Self::Cursor
    }

    /// The arguments of the command that succeeds if the server is there, where asking starts
    /// no other server; otherwise its [`Self::settings`] say it.
    pub fn look(self) -> Option<[&'static str; 3]> {
        matches!(self, Self::ClaudeCode | Self::Codex).then_some(["mcp", "get", MCP_NAME])
    }

    pub fn settings(self) -> Option<Settings> {
        let (files, section): (&[&str], _) = match self {
            Self::ClaudeCode | Self::Codex => return None,
            Self::Cursor => (&[".cursor/mcp.json"], "mcpServers"),
            Self::Gemini => (&[".gemini/settings.json"], "mcpServers"),
            Self::OpenCode => (
                &[
                    ".config/opencode/opencode.jsonc",
                    ".config/opencode/opencode.json",
                ],
                "mcp",
            ),
        };
        Some(Settings { files, section })
    }

    /// What to put into the settings by hand.
    pub fn entry(self, server: &[String]) -> Option<String> {
        let entry = match self {
            Self::OpenCode => json!({ "type": "local", "command": server }),
            _ => crate::setup_entry::stdio(server),
        };
        let s = self.settings()?;
        let file = s.files.last()?;
        let entry = json!({ s.section: { MCP_NAME: entry } });
        Some(format!("in ~/{file}: {entry}"))
    }
}
