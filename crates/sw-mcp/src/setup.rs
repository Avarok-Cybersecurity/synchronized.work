//! `sw-mcp setup`: everything a new machine needs, one step after the other. Each step first looks
//! whether it is done, so running it again changes only what is missing. What it decides is here;
//! what it touches is behind [`Host`].

use crate::setup_agents::{Agent, Standing};
use crate::terminal::Terminal;

/// The name an agent knows this server by (README, "Getting started").
pub const MCP_NAME: &str = "synchronized-work";

/// This account's machines, as the daemon lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Machines {
    pub online: bool,
    pub offline_because: Option<String>, // once a sign-in failed
    pub devices: Vec<Listed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub this: bool,
    /// The synchronized.work app, which gets a copy of what the machines write each other.
    pub app: bool,
}

pub trait Host {
    /// Whose account this machine is signed in to.
    fn account(&mut self) -> Option<String>;
    /// Signs in through the terminal; answers with the account.
    fn sign_in(&mut self, t: &mut impl Terminal) -> impl Future<Output = Result<String, String>>;
    fn service_installed(&mut self) -> Result<bool, String>;
    /// Whether the daemon that answers is another build than this one, as after an update.
    fn runs_another_build(&mut self) -> impl Future<Output = bool>;
    /// Answers whether it runs now, or only from the next login on.
    fn install_service(&mut self) -> Result<bool, String>;
    /// Whether this user's services outlive their login; `None` where that is not a question.
    fn lingers(&mut self) -> Option<bool>;
    fn linger(&mut self) -> Result<(), String>;
    fn agent(&mut self, agent: Agent) -> impl Future<Output = Standing>;
    fn add_to(&mut self, agent: Agent) -> impl Future<Output = Result<(), String>>;
    /// How a person adds it themselves: the command `add_to` runs, or the entry it writes.
    fn by_hand(&self, agent: Agent) -> String;
    fn has_grok_bot(&self) -> bool;
    fn machines(&mut self) -> impl Future<Output = Result<Machines, String>>;
    fn pause(&mut self) -> impl Future<Output = ()>;
}

/// Looks this many times, a [`Host::pause`] apart, before saying that the daemon is not there.
const LOOKS: u32 = 30;
/// The list has settled once it is the same this many times running: a machine that just came
/// online hears of the others one by one.
const SETTLED: u32 = 3;

/// Asks a yes/no question whose answer is yes unless the person says no.
fn yes(t: &mut impl Terminal, assume_yes: bool, question: &str) -> Result<bool, String> {
    if assume_yes {
        t.say(&format!("{question} yes"));
        return Ok(true);
    }
    loop {
        let answer = t
            .ask(&format!("{question} [Y/n] "))?
            .ok_or("no answer; run `sw-mcp setup` again, or `sw-mcp setup --yes`")?;
        match answer.trim().to_ascii_lowercase().as_str() {
            "" | "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => t.say("Please answer y or n."),
        }
    }
}

pub async fn run(
    t: &mut impl Terminal,
    host: &mut impl Host,
    assume_yes: bool,
) -> Result<(), String> {
    if !assume_yes && !t.interactive() {
        return Err("setup asks questions, and this is not a terminal: run `sw-mcp setup` in one, or `sw-mcp setup --yes`".into());
    }
    match host.account() {
        Some(account) => t.say(&format!("Sign-in: done, account {account}.")),
        None => {
            let account = host.sign_in(t).await?;
            t.say("");
            t.say(&format!("Sign-in: done now, account {account}."));
        }
    }
    let mut undone = Vec::new();
    if let Err(e) = service(t, host, assume_yes).await {
        t.say(&format!("Service: could not set it up: {e}"));
        undone.push("the service");
    }
    undone.extend(agents(t, host, assume_yes).await?);
    if let Err(e) = prove(t, host).await {
        t.say(&format!("Your machines: {e}"));
        undone.push("reaching synchronized.work");
    }
    if undone.is_empty() {
        t.say("");
        t.say("This machine is ready. Agents started from now on can use it.");
        return Ok(());
    }
    Err(format!(
        "not finished: {}. Run `sw-mcp setup` again once that is sorted out.",
        undone.join(", ")
    ))
}

async fn service(
    t: &mut impl Terminal,
    host: &mut impl Host,
    assume_yes: bool,
) -> Result<(), String> {
    if host.service_installed()? {
        t.say(if !host.runs_another_build().await {
            "Service: already set up, at every login."
        } else if host.install_service()? {
            "Service: restarted, to run this version."
        } else {
            "Service: runs this version from your next login on."
        });
    } else if yes(t, assume_yes, "Service: run sw-mcp at every login?")? {
        t.say(if host.install_service()? {
            "Service: installed and running."
        } else {
            "Service: starts at your next login. Until then, run `sw-mcp daemon` in another window."
        });
    } else {
        t.say("Service: not installed. Keep `sw-mcp daemon` running yourself.");
        return Ok(());
    }
    if host.lingers() == Some(false) {
        let question = "Service: this machine stops it when you log out. Keep it running then too?";
        if yes(t, assume_yes, question)? {
            host.linger()?;
            t.say("Service: it now keeps running while nobody is logged in.");
        } else {
            t.say("Service: it stops when you log out.");
        }
    }
    Ok(())
}

/// Offers every agent that is here, one question each; answers with those it failed for.
async fn agents(
    t: &mut impl Terminal,
    host: &mut impl Host,
    assume_yes: bool,
) -> Result<Vec<&'static str>, String> {
    let (mut undone, mut added) = (Vec::new(), Vec::new());
    let mut found = false;
    for agent in Agent::ALL {
        let name = agent.label();
        match host.agent(agent).await {
            Standing::Missing => continue,
            Standing::Added => {
                t.say(&format!("{name}: already added."));
                added.push(agent);
            }
            Standing::Unclear(why) => {
                t.say(&format!(
                    "{name}: could not read its settings, so they stay as they are: {why}"
                ));
                t.say(&format!("  To add it yourself: {}", host.by_hand(agent)));
                undone.push(name);
            }
            Standing::NotAdded => {
                let file = agent.settings().filter(|_| !agent.has_command());
                let how = file.and_then(|s| s.files.first());
                let how = how
                    .map(|f| format!(" This writes to ~/{f}."))
                    .unwrap_or_default();
                let question = format!("{name}: add synchronized.work to all your sessions?{how}");
                if !yes(t, assume_yes, &question)? {
                    t.say(&format!(
                        "{name}: not added. To do it later: {}",
                        host.by_hand(agent)
                    ));
                } else if let Err(e) = host.add_to(agent).await {
                    t.say(&format!("{name}: could not add it: {e}"));
                    undone.push(name);
                } else {
                    t.say(&format!("{name}: added."));
                    added.push(agent);
                }
            }
        }
        found = true;
    }
    if !found {
        let all = Agent::ALL.map(Agent::label).join(", ");
        t.say(&format!(
            "Agents: found none of {all} here. Once there is one, run setup again."
        ));
    }
    let look: Vec<&str> = added
        .iter()
        .filter(|a| !a.is_pushed_to())
        .map(|a| a.label())
        .collect();
    if !look.is_empty() {
        t.say(&format!(
            "Notes: only Claude Code is shown one as it arrives. In {}, ask the agent to look at the scratchpad, or to wait for a note.",
            look.join(" and ")
        ));
    }
    if host.has_grok_bot() {
        t.say("Grok Bot: nothing changed. It starts servers like this one on a computer of its maker's, not on this machine, so it cannot be added here. This machine can wake it when a note comes: give the bot a routine with a webhook trigger, then run `sw-mcp wake set grok-bot --url <its address>` (README, \"Waking an agent that does not listen\").");
    }
    Ok(undone)
}

/// The proof that it all works: the node knows this machine, and says which others there are.
async fn prove(t: &mut impl Terminal, host: &mut impl Host) -> Result<(), String> {
    t.say("Your machines: asking synchronized.work ...");
    let (mut last, mut same) = (Err("the daemon has not answered".to_owned()), 0);
    for _ in 0..LOOKS {
        let now = host.machines().await;
        let here = now
            .as_ref()
            .is_ok_and(|m| m.online && m.devices.iter().any(|d| d.this));
        same = if here && now == last { same + 1 } else { 1 };
        last = now;
        if here && same >= SETTLED {
            break;
        }
        host.pause().await;
    }
    let machines = last?;
    if !machines.online || !machines.devices.iter().any(|d| d.this) {
        let mut said = "the daemon runs but has not reached synchronized.work yet".to_owned();
        said.extend(machines.offline_because.map(|why| format!(": {why}")));
        return Err(said);
    }
    for d in &machines.devices {
        let what = match d {
            Listed { this: true, .. } => "  (this one)",
            Listed { app: true, .. } => {
                "  (the synchronized.work app: gets a copy of the notes between your machines)"
            }
            _ => "",
        };
        t.say(&format!("  {}{what}", d.name));
    }
    if machines.devices.iter().filter(|d| !d.app).count() == 1 {
        t.say("Run the same line on your next machine, and it appears here.");
    }
    Ok(())
}
