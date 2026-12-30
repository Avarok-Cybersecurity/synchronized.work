//! What the daemon can be asked about hand-offs, each as an agent ([`super::Request::As`]) or as
//! the person at this machine.

use serde::{Deserialize, Serialize};

/// A job for one agent on one machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferIn {
    /// `machine/agent`, also on this machine.
    pub to: String,
    pub goal: String,
    pub known: Option<String>,
    /// The checkout [`Self::files`] are in, as `sw_model::work::repo_key` names it.
    pub repo: Option<String>,
    /// From that checkout's root.
    pub files: Vec<String>,
    pub limits: Option<String>,
    pub not_to_touch: Option<String>,
    pub done_means: String,
    /// From now.
    pub answer_by_s: u64,
    /// Absent: what this machine's configuration says.
    pub quiet_s: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SayIn {
    pub hand: String,
    /// A step an agent or a person takes (`sw_model::handoff::Step`).
    pub step: String,
    pub text: Option<String>,
    pub seen: Vec<String>,
    pub guessed: Vec<String>,
    pub spent: Option<String>,
    /// The turn a person was shown at a terminal and typed yes to. What is said without a name is
    /// said as the person, and is refused without this: also from an older or hand-made call,
    /// which is why leaving it out is allowed and means no.
    #[serde(default)]
    pub confirmed_turn: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hand_op", rename_all = "snake_case", deny_unknown_fields)]
pub enum HandRequest {
    Offer(OfferIn),
    Say(SayIn),
    /// The ones the asking agent takes part in, or all; with `over`, also those that ended.
    List {
        over: bool,
    },
}
