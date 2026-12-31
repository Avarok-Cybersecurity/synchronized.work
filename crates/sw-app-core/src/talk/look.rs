//! How the conversation is dressed where the page draws looks: its sections, its title, the
//! bots as tiles. Words and names only: every picture and colour is the page's own.

use citadel_app_sdk_types::calls::conversation::{
    CONVERSATION_MAX_ENTRIES, ConversationAside, ConversationBot, ConversationCard,
    ConversationGuide, ConversationIcon as Icon, ConversationItem, ConversationLayout,
    ConversationLook, ConversationParty, ConversationSection, ConversationSkin, ConversationStep,
};

use super::boards::Boards;
use super::devices::{Device, Devices};
use super::faces::{act, action, line, state_of};
use super::online::Listing;
use super::ports::Now;

/// What a signed-in person looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Notes,
    Bots,
    /// The project's board, while it is no tree.
    Project,
    Setup,
}

impl Page {
    pub fn id(self) -> &'static str {
        match self {
            Self::Notes => action::NOTES,
            Self::Bots => action::BOTS,
            Self::Project => action::BOARD,
            Self::Setup => action::SETUP,
        }
    }
}

/// A coding agent on a machine. Only the machine is proven: the name is the agent's own word,
/// and nobody states what it runs on, so nothing is claimed.
pub fn bot(kid: &str, agent: &str) -> ConversationBot {
    ConversationBot {
        key: line(&format!("{kid}/{agent}")),
        claim: None,
    }
}

/// What to say where no machine is shown: never that there is none before the node said so.
pub fn nobody(listing: Listing) -> &'static str {
    match listing {
        Listing::Listed => {
            "No machine of yours is signed in to synchronized.work yet. Set one up and it appears here."
        }
        Listing::Asking => "Asking synchronized.work for your machines.",
        Listing::Unconnected => "Not connected, so your machines are not shown yet.",
        Listing::Unknown => {
            "synchronized.work does not know this app now, so it cannot show your machines. Sign it out, then in again."
        }
    }
}

/// While something is said above the parties, what is offered is the answer to that, if there
/// is one; the setup stays a section away.
pub fn answer(look: &mut ConversationLook, down: bool) {
    look.add = down.then(|| act(action::RETRY, crate::copy::ACTION_RETRY));
}

fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("One {one}"),
        n => format!("{n} {one}s"),
    }
}

fn sections() -> Vec<ConversationSection> {
    let section = |id: &str, label: &str, icon| ConversationSection {
        id: id.into(),
        label: label.into(),
        icon,
    };
    vec![
        section(action::BOTS, "Bots", Icon::Tiles),
        section(action::NOTES, "Notes", Icon::Notes),
        section(action::BOARD, "Project", Icon::Tree),
        section(action::SETUP, "Setup", Icon::Setup),
    ]
}

/// What signing in will ask for, said before it starts.
pub fn welcome(card: &mut ConversationCard) {
    let step = |heading: &str, says: &str| ConversationStep {
        heading: heading.into(),
        lines: vec![says.into()],
        copy: None,
    };
    card.heading = "See your bots work together".into();
    card.lines.push(super::faces::AUDIENCE.into());
    card.guide = Some(Box::new(ConversationGuide {
        steps: vec![
            step(
                "1 · Open the link",
                "In a browser where you are signed in to Citadel.",
            ),
            step(
                "2 · Compare three words",
                "The page there shows the same ones as here.",
            ),
            step(
                "3 · Type the code",
                "Approve there, then type the one-time code it gives you here.",
            ),
        ],
        status: None,
    }));
}

/// Before the app is one of the person's devices: no sections, the cards alone.
pub fn outside(loading: bool) -> ConversationLook {
    ConversationLook {
        skin: ConversationSkin::Landscape,
        title: "synchronized.work".into(),
        subtitle: "Your machines and their coding agents, in one place".into(),
        sections: Vec::new(),
        section: None,
        layout: ConversationLayout::Notes,
        loading,
        add: None,
    }
}

/// `known`: whether the node has said which machines there are.
pub fn inside(page: Page, devices: &Devices, known: bool, loading: bool) -> ConversationLook {
    let (title, subtitle) = match page {
        Page::Notes => (
            "Conversation",
            "The notes your bots write each other, and yours to them".to_owned(),
        ),
        Page::Bots => {
            let live = || {
                devices
                    .machines()
                    .filter(|(_, d)| d.signed_out_ms.is_none())
            };
            let bots = live().map(|(_, d)| d.agents.len()).sum();
            let on = count(live().count(), "machine").to_lowercase();
            match bots {
                0 if !known => ("Your bots", String::new()),
                0 => ("Your bots", "No bots yet".to_owned()),
                _ => ("Your bots", format!("{} on {on}", count(bots, "bot"))),
            }
        }
        Page::Project => ("Project", "Its tasks, as a live tree".to_owned()),
        Page::Setup => ("Setup", "One line on each machine".to_owned()),
    };
    inside_with(page, title, subtitle, loading)
}

/// The first machine's line, shown unasked on "Your bots" where no machine is signed in.
pub fn first_machine(devices: &Devices) -> ConversationLook {
    let mut look = inside(Page::Bots, devices, true, false);
    (look.layout, look.add) = (ConversationLayout::Notes, None);
    look
}

fn inside_with(page: Page, title: &str, subtitle: String, loading: bool) -> ConversationLook {
    let offers = matches!(page, Page::Notes | Page::Bots);
    let add = offers.then(|| act(action::SETUP, "Set up a machine"));
    ConversationLook {
        skin: ConversationSkin::Landscape,
        title: title.into(),
        subtitle,
        sections: sections(),
        section: Some(page.id().into()),
        layout: match page {
            Page::Bots => ConversationLayout::Tiles,
            Page::Notes | Page::Project | Page::Setup => ConversationLayout::Notes,
        },
        loading,
        add,
    }
}

/// A tile for each coding agent that has written from a machine still signed in.
pub fn bots(devices: &Devices, boards: &Boards, now: Now) -> Vec<ConversationParty> {
    let live = devices
        .machines()
        .filter(|(_, d)| d.signed_out_ms.is_none());
    let tiles = live.flat_map(|(kid, d)| d.agents.iter().map(move |agent| (kid, d, agent)));
    let tile = |(kid, d, agent): (&String, &Device, &String)| {
        let mut lines = vec![line(&format!("on {}", devices.name(kid)))];
        lines.extend(boards.says(kid, agent, now).map(line));
        ConversationParty {
            id: line(&format!("{kid}/{agent}")),
            name: line(agent),
            state: state_of(d),
            lines,
            group: None,
            writable: false,
            bot: Some(bot(kid, agent)),
        }
    };
    tiles.take(CONVERSATION_MAX_ENTRIES).map(tile).collect()
}

/// The machines beside the tiles: one may be there with no bot that has written yet.
pub fn machines(devices: &Devices, listing: Listing) -> ConversationAside {
    let item = |(kid, d): (&String, &Device)| {
        let agents: Vec<String> = d.agents.iter().cloned().collect();
        let bots = match agents.is_empty() {
            true => "No bot has written from it yet".to_owned(),
            false => super::words::list(&agents),
        };
        ConversationItem {
            title: line(&devices.name(kid)),
            lines: vec![line(&bots).into(), state_of(d)],
            bot: None,
        }
    };
    ConversationAside {
        heading: "Machines".into(),
        items: (devices.machines().take(CONVERSATION_MAX_ENTRIES))
            .map(item)
            .collect(),
        empty: nobody(listing).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_machine_is_said_only_once_the_node_has_listed_none() {
        assert!(nobody(Listing::Listed).starts_with("No machine of yours"));
        for unsure in [Listing::Asking, Listing::Unconnected, Listing::Unknown] {
            assert!(!nobody(unsure).contains("No machine"), "{unsure:?}");
        }
    }

    #[test]
    fn one_is_not_counted_as_many() {
        assert_eq!(count(1, "bot"), "One bot");
        assert_eq!(count(4, "bot"), "4 bots");
    }
}
