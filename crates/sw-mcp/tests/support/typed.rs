//! A terminal that a test types into: what `sw-mcp` said, and the lines still to be typed.
//! Stand-in, justified: it replaces only the person and the tty; `tests/tmux_sign_in.rs` drives the
//! real ones.
#![allow(dead_code)]

use std::collections::VecDeque;

use sw_mcp::terminal::Terminal;

#[derive(Debug, Default)]
pub struct Typed {
    pub person: bool,
    pub lines: VecDeque<&'static str>,
    pub said: String,
    pub copied: Vec<String>,
}

impl Typed {
    pub fn person(lines: &[&'static str]) -> Self {
        Self {
            person: true,
            lines: lines.iter().copied().collect(),
            ..Self::default()
        }
    }
}

impl Terminal for Typed {
    fn interactive(&self) -> bool {
        self.person
    }
    fn say(&mut self, line: &str) {
        self.said.push_str(line);
        self.said.push('\n');
    }
    fn ask(&mut self, prompt: &str) -> Result<Option<String>, String> {
        self.said.push_str(prompt);
        Ok(self.lines.pop_front().map(|l| format!("{l}\n")))
    }
    fn copy(&mut self, text: &str) -> String {
        self.copied.push(text.into());
        "copy: said what it can promise".into()
    }
}
