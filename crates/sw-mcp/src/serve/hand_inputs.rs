//! The hand-off tools' arguments.

use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OfferInput {
    /// The one agent it is for, as `machine/agent` (device_list has the names), also on this machine.
    pub to: String,
    /// The job in one line (at most 280 bytes).
    pub goal: String,
    /// What you already found out, so that it is not done again.
    pub known: Option<String>,
    /// The files or directories it will change, from the repository's root. They are held for
    /// whoever takes it. Leave it out for a job that only reads.
    pub files: Option<Vec<String>>,
    /// A directory inside the checkout the files are in, if it is not this session's own.
    pub directory: Option<String>,
    /// How much time or money it may take.
    pub limits: Option<String>,
    /// What it must leave alone.
    pub not_to_touch: Option<String>,
    /// What must be true, and what you want to see, for it to be done.
    pub done_means: String,
    /// Minutes until you want to know that it was taken; then its machine is also asked whether
    /// it is still there.
    pub answer_by_minutes: u64,
    /// Minutes without a sign of life before you are told. Name more for a job with long builds;
    /// leave it out for this machine's usual number.
    pub quiet_minutes: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SayInput {
    /// The hand-off's name, from the offer or handoff_list.
    pub hand: String,
    /// If it was offered to you: `taken`, `declined`, `asks` (whoever offered it), `asks_owner`
    /// (your user, for what only a person may decide), `finished`. If you offered it: `answered`,
    /// `checked`, `sent_back`, `cancelled`.
    pub step: String,
    /// The reason, the question or the answer.
    pub text: Option<String>,
    /// For `finished`: what you observed, each with its evidence (a command and its output, or
    /// file:line). At least one.
    pub seen: Option<Vec<String>>,
    /// For `finished`: what you suppose but did not observe.
    pub guessed: Option<Vec<String>>,
    /// For `finished`: what it took, in time, tokens or money.
    pub spent: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HandListInput {
    /// Also those that were checked, declined or cancelled.
    pub over: Option<bool>,
}
