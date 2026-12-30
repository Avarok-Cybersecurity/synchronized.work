//! A kept note as a row of the conversation.

use citadel_app_sdk_types::calls::conversation::{ConversationAck, ConversationRow};

use super::devices::Devices;
use super::faces::line;
use super::notes::{Answer, Note, Reply};
use super::ports::Now;
use super::words;

/// The party of what is written in this app.
pub const ME: &str = "me";

/// `dressed`: the page draws bots, so the row says which one wrote it.
pub fn row(id: &str, n: &Note, devices: &Devices, now: Now, dressed: bool) -> ConversationRow {
    let by_app = n.own || devices.get(&n.from).is_some_and(|d| d.app);
    let agent = n.agent.as_ref().filter(|_| dressed && !by_app);
    let to: Vec<String> =
        n.to.iter()
            .filter_map(|cid| devices.machine_at(*cid))
            .cloned()
            .collect();
    let agents: Vec<(String, String)> = n
        .agents
        .iter()
        .filter_map(|(tag, agent)| Some((devices.tagged(tag)?.clone(), agent.clone())))
        .collect();
    let mut parties = to.clone();
    for (kid, _) in &agents {
        if !parties.contains(kid) {
            parties.push(kid.clone());
        }
    }
    ConversationRow {
        id: id.to_owned(),
        from: if n.own { ME.into() } else { n.from.clone() },
        sender: sender(n, devices),
        own: n.own,
        to_label: Some(line(&to_label(n, &to, &agents, devices))),
        to: parties,
        at_ms: n.at_ms,
        text: n.text.clone(),
        waiting: waiting(n, &to, &agents, devices, now).map(|w| line(&w)),
        acks: n.answers.iter().map(|a| ack(a, devices)).collect(),
        bot: agent.map(|agent| super::look::bot(&n.from, agent)),
    }
}

/// Only the machine is proven; a name is its agent's own word.
fn sender(n: &Note, devices: &Devices) -> String {
    if n.own {
        return "You".into();
    }
    let machine = devices.name(&n.from);
    let written_in_app = devices.get(&n.from).is_some_and(|d| d.app);
    line(&match &n.agent {
        _ if written_in_app => format!("You, in the app {machine}"),
        Some(agent) => format!("{machine} · calls itself {agent}"),
        None => machine,
    })
}

fn to_label(n: &Note, to: &[String], agents: &[(String, String)], devices: &Devices) -> String {
    if !agents.is_empty() {
        let names: Vec<String> = agents
            .iter()
            .map(|(kid, agent)| format!("{agent} on {}", devices.name(kid)))
            .collect();
        return words::list(&names);
    }
    let others = devices
        .machines()
        .filter(|(kid, d)| **kid != n.from && d.signed_out_ms.is_none());
    let others: Vec<&String> = others.map(|(kid, _)| kid).collect();
    if others.len() > 1 && others.iter().all(|kid| to.contains(kid)) {
        return "every machine".into();
    }
    let mut names: Vec<String> = to.iter().map(|kid| devices.name(kid)).collect();
    let known = |cid: &&u64| devices.machine_at(**cid).is_some() || devices.is_app_at(**cid);
    let unknown = n.to.len() - n.to.iter().filter(known).count();
    names.extend(match unknown {
        0 => None,
        1 => Some("another device".into()),
        more => Some(format!("{more} other devices")),
    });
    if names.is_empty() {
        return "this app only".into();
    }
    words::list(&names)
}

fn waiting(
    n: &Note,
    to: &[String],
    agents: &[(String, String)],
    devices: &Devices,
    now: Now,
) -> Option<String> {
    let answered = |kid: &String| n.answers.iter().any(|a| a.by == *kid);
    let mut owed: Vec<String> = Vec::new();
    for kid in to.iter().chain(agents.iter().map(|(kid, _)| kid)) {
        let name = devices.name(kid);
        if !answered(kid) && !devices.is_signed_out(kid) && !owed.contains(&name) {
            owed.push(name);
        }
    }
    let names = words::list(&owed);
    match (owed.is_empty(), n.exp_ms > now.ms) {
        (true, _) => None,
        (false, true) => Some(format!("Waiting for {names}")),
        (false, false) => Some(format!("Not acknowledged by {names}, and no longer open")),
    }
}

fn ack(a: &Answer, devices: &Devices) -> ConversationAck {
    let machine = devices.name(&a.by);
    let by = match &a.agent {
        Some(agent) => format!("{agent} on {machine}"),
        None => machine,
    };
    let (by, text) = match &a.reply {
        Reply::None => (by, None),
        Reply::Text(t) => (by, Some(t.clone())),
        Reply::Sealed => (
            format!("{by}, with an answer this app got no copy of"),
            None,
        ),
    };
    ConversationAck {
        by: line(&by),
        at_ms: a.at_ms,
        text,
    }
}
