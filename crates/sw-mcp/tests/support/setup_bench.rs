//! A machine for `sw-mcp setup` to work on that records what was asked of it.
#![allow(dead_code)]

use sw_mcp::setup::{Host, Listed, Machines};
use sw_mcp::setup_agents::{Agent, Standing};
use sw_mcp::terminal::Terminal;

pub struct Bench {
    pub account: Option<String>,
    pub service: bool,
    pub service_fails: bool,
    pub another_build: bool,
    /// Installing the service also starts it.
    pub starts_now: bool,
    pub lingers: Option<bool>,
    /// The agents that are here; the others are missing.
    pub agents: Vec<(Agent, Standing)>,
    pub grok_bot: bool,
    /// What the daemon answers, look by look; the last one stays.
    pub looks: Vec<Machines>,
    pub did: Vec<&'static str>,
}

pub fn machines(online: bool, names: &[(&str, bool)]) -> Machines {
    let listed = |(name, this): &(&str, bool)| Listed {
        name: (*name).to_owned(),
        this: *this,
        app: false,
    };
    Machines {
        online,
        offline_because: None,
        devices: names.iter().map(listed).collect(),
    }
}

/// A machine nothing was done on yet.
pub fn fresh() -> Bench {
    Bench {
        account: None,
        service: false,
        service_fails: false,
        another_build: false,
        starts_now: true,
        lingers: Some(false),
        agents: vec![(Agent::ClaudeCode, Standing::NotAdded)],
        grok_bot: false,
        looks: vec![
            machines(false, &[]),
            machines(true, &[("build-box", true)]),
            machines(true, &[("build-box", true), ("laptop", false)]),
        ],
        did: vec![],
    }
}

impl Host for Bench {
    fn account(&mut self) -> Option<String> {
        self.account.clone()
    }
    async fn sign_in(&mut self, _: &mut impl Terminal) -> Result<String, String> {
        self.did.push("sign in");
        self.account = Some("3for-j6ft".into());
        Ok("3for-j6ft".into())
    }
    fn service_installed(&mut self) -> Result<bool, String> {
        Ok(self.service)
    }
    async fn runs_another_build(&mut self) -> bool {
        self.another_build
    }
    fn install_service(&mut self) -> Result<bool, String> {
        if self.service_fails {
            return Err("systemctl: not found".into());
        }
        self.did.push("service");
        self.service = true;
        Ok(self.starts_now)
    }
    fn lingers(&mut self) -> Option<bool> {
        self.lingers
    }
    fn linger(&mut self) -> Result<(), String> {
        self.did.push("linger");
        self.lingers = Some(true);
        Ok(())
    }
    async fn agent(&mut self, agent: Agent) -> Standing {
        let here = self.agents.iter().find(|(a, _)| *a == agent);
        here.map_or(Standing::Missing, |(_, s)| s.clone())
    }
    async fn add_to(&mut self, agent: Agent) -> Result<(), String> {
        self.did.push(agent.program());
        if agent == Agent::OpenCode {
            return Err("OpenCode did not take it".into());
        }
        let here = self.agents.iter_mut().find(|(a, _)| *a == agent);
        here.unwrap().1 = Standing::Added;
        Ok(())
    }
    fn by_hand(&self, agent: Agent) -> String {
        format!("{} mcp add ...", agent.program())
    }
    fn has_grok_bot(&self) -> bool {
        self.grok_bot
    }
    async fn machines(&mut self) -> Result<Machines, String> {
        if self.looks.len() > 1 {
            return Ok(self.looks.remove(0));
        }
        self.looks.first().cloned().ok_or("not running".into())
    }
    async fn pause(&mut self) {}
}
